//! Authored `.effect.ron` files in the tool (RENDER-2D WP17.1): catalog constants and
//! validation diagnostics with file, field and nearest name.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "thrum-effect-files-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(path.join("assets/effects")).expect("scratch assets/effects");
        Self(path)
    }

    fn write(&self, rel: &str, text: impl AsRef<[u8]>) {
        let path = self.0.join("assets").join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, text).expect("write asset");
    }

    fn catalog(&self) -> Result<String, String> {
        thrum_cli::asset_catalog(&self.0.join("assets"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

#[test]
fn valid_effect_files_are_named_in_catalog_as_effect_assets() {
    let scratch = Scratch::new();
    scratch.write(
        "fx/fx.sheet.ron",
        "Sheet(grid: (8, 8), frames: [\"spark\", \"smoke\"], clips: {\"puff\": Clip(frames: [\"smoke\"], fps: 8.0)})\n",
    );
    scratch.write(
        "effects/sparks.effect.ron",
        r#"Effect(
            sprite: Frame("fx/spark"),
            count: 24,
            from: Circle(0.2),
            life: (0.2, 0.5),
            speed: (2.0, 5.0),
            direction: (0.0, 6.2831855),
            gravity: (0.0, -9.8),
            drag: 1.5,
            size: [(0.0, 0.2), (1.0, 0.0)],
            color: [(0.0, (1.0, 0.9, 0.4, 1.0)), (1.0, (1.0, 0.2, 0.0, 0.0))],
            glow: 0.8,
            unlit: true,
            layer: 3,
        )"#,
    );
    scratch.write(
        "effects/rain.effect.ron",
        r"Effect(
            rate: 60.0,
            from: Rect(20.0, 1.0),
            life: (0.8, 1.2),
            speed: (12.0, 14.0),
            direction: (-1.7, -1.7),
        )",
    );

    let catalog = scratch
        .catalog()
        .unwrap_or_else(|finding| panic!("expected valid catalog, got:\n{finding}"));
    for expected in [
        "pub mod r#effects {",
        "pub const SPARKS: ::thrum::EffectAsset = ::thrum::EffectAsset::new(\"effects/sparks\");",
        "pub const RAIN: ::thrum::EffectAsset = ::thrum::EffectAsset::new(\"effects/rain\");",
    ] {
        assert!(
            catalog.contains(expected),
            "missing {expected} in:\n{catalog}"
        );
    }
}

/// It would be drawn as nothing, with nobody told.
#[test]
fn an_effect_with_another_ending_is_told_its_name() {
    for (file, text) in [
        (
            "effects/flame.ron",
            "// Of the lantern.\nEffect3d(rate: 34)\n",
        ),
        ("effects/dust.effects.ron", "Effect(count: 4)\n"),
    ] {
        let scratch = Scratch::new();
        scratch.write(file, text);
        let name = file.split(['/', '.']).nth(1).expect("a name");
        let told = scratch.catalog().expect_err("no effect of that name");
        assert!(
            told.contains(file) && told.contains("holds an effect"),
            "{told}"
        );
        assert!(
            told.contains(&format!("Name it {name}.effect.ron")),
            "{told}"
        );
    }
    // A game's own content has words of its own.
    let scratch = Scratch::new();
    scratch.write("content/spells/frost.ron", "Effect(slows: 3)\n");
    scratch.write("content/spells/old.ron", b"Effect(name: \"Gel\xe9e\")\n");
    assert!(scratch.catalog().is_ok());
}

#[test]
fn misspelt_field_fails_with_file_field_and_nearest_name() {
    let scratch = Scratch::new();
    scratch.write(
        "effects/bad_field.effect.ron",
        "Effect(\n    count: 10,\n    gravitiy: (0.0, -9.8),\n)\n",
    );
    let err = scratch
        .catalog()
        .expect_err("misspelt field must be refused");
    assert!(
        err.contains("bad_field.effect.ron"),
        "missing file in: {err}"
    );
    assert!(err.contains("gravitiy"), "missing field in: {err}");
    assert!(err.contains("gravity"), "missing nearest name in: {err}");
}

#[test]
fn reversed_range_ends_fail_with_file_and_field() {
    let scratch = Scratch::new();
    scratch.write(
        "effects/bad_range.effect.ron",
        "Effect(\n    count: 10,\n    life: (0.8, 0.2),\n)\n",
    );
    let err = scratch
        .catalog()
        .expect_err("reversed range must be refused");
    assert!(
        err.contains("bad_range.effect.ron"),
        "missing file in: {err}"
    );
    assert!(err.contains("life"), "missing field in: {err}");
}

#[test]
fn missing_sheet_frame_fails_with_file_field_and_nearest_name() {
    let scratch = Scratch::new();
    scratch.write(
        "fx/fx.sheet.ron",
        "Sheet(grid: (8, 8), frames: [\"spark\", \"smoke\"])\n",
    );
    scratch.write(
        "effects/bad_frame.effect.ron",
        "Effect(\n    sprite: Frame(\"fx/spak\"),\n    count: 8,\n)\n",
    );
    let err = scratch
        .catalog()
        .expect_err("missing frame must be refused");
    assert!(
        err.contains("bad_frame.effect.ron"),
        "missing file in: {err}"
    );
    assert!(err.contains("sprite"), "missing field in: {err}");
    assert!(err.contains("fx/spark"), "missing nearest frame in: {err}");
}

#[test]
fn key_outside_zero_to_one_fails_with_file_and_field() {
    let scratch = Scratch::new();
    scratch.write(
        "effects/bad_key.effect.ron",
        "Effect(\n    count: 8,\n    size: [(0.0, 0.2), (1.25, 0.0)],\n)\n",
    );
    let err = scratch
        .catalog()
        .expect_err("out-of-range size key must be refused");
    assert!(err.contains("bad_key.effect.ron"), "missing file in: {err}");
    assert!(err.contains("size"), "missing field in: {err}");

    let scratch2 = Scratch::new();
    scratch2.write(
        "effects/bad_color_key.effect.ron",
        "Effect(\n    count: 8,\n    color: [(-0.1, (1.0, 1.0, 1.0, 1.0))],\n)\n",
    );
    let err2 = scratch2
        .catalog()
        .expect_err("out-of-range color key must be refused");
    assert!(
        err2.contains("bad_color_key.effect.ron"),
        "missing file in: {err2}"
    );
    assert!(err2.contains("color"), "missing field in: {err2}");
}

#[test]
fn a_3d_effect_file_has_fields_of_its_own() {
    let scratch = Scratch::new();
    scratch.write(
        "effects/smoke.effect.ron",
        "// Behind a shot.\nEffect3d(look: Puff, count: 6, from: Sphere(0.02), cone: 40.0, gravity: (0.0, 0.3, 0.0), glow: 3.0)\n",
    );
    let catalog = scratch.catalog().expect("a 3D effect");
    assert!(
        catalog.contains("EffectAsset::new(\"effects/smoke\")"),
        "{catalog}"
    );
    for (text, named) in [
        ("Effect3d(cones: 4.0)", "cone"),
        ("Effect3d(count: 1, direction: 0.5)", "direction"),
        ("Effect3d(cone: 400.0)", "0 to 360 degrees"),
        ("Effect3d(stretch: -1.0)", "stretch"),
        ("Effect3d(stretch: 0.1, flat: true)", "flat"),
        ("Effect3d(from: Disc(-1.0))", "from"),
        ("Effect3d(life: (0.8, 0.2))", "life"),
        ("Effect3d(from: Circle(1.0))", "Circle"),
    ] {
        scratch.write("effects/smoke.effect.ron", text);
        let error = scratch.catalog().expect_err(text);
        assert!(
            error.contains("smoke.effect.ron") && error.contains(named),
            "{text}: {error}"
        );
    }
}
