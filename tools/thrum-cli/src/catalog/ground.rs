//! What ground is made of: a folder of pictures for each soil, and the grey pictures that say where
//! one is painted.
//!
//! A soil is cooked like a model. A map is compiled into the game, because a rule asks which soil
//! lies where: its hash is in the catalog, and a saved map is a changed program.
use crate::fs;
use std::{collections::BTreeMap, path::Path};

use serde_json::{Value, json};
use thrum_asset::ContentHash;

const ENDING: &str = ".map.png";

pub(crate) fn is_map(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.len() > ENDING.len() && name.ends_with(ENDING))
}

/// Whether a file under `assets/` is a picture of a soil.
pub(super) fn is_soil(path: &Path) -> bool {
    thrum_cook::soil_folder(path).is_some()
}

/// A record for each soil and each map under `root`.
pub(super) fn records(root: &Path, json_mode: bool) -> crate::Result<Vec<Value>> {
    let name = |file: &Path| -> crate::Result<String> {
        let path = file.strip_prefix(root)?.to_str();
        let path = path.ok_or("the names of soils and maps need to be UTF-8")?;
        Ok(path.replace(std::path::MAIN_SEPARATOR, "/"))
    };
    let files = super::files(root)?;
    let mut folders = BTreeMap::<_, Vec<&Path>>::new();
    for file in &files {
        if let Some(folder) = thrum_cook::soil_folder(file) {
            folders.entry(folder).or_default().push(file);
        }
    }
    let refused = |file: &Path, message: String, fix: &str| {
        let finding = json!({"code": "T0611", "file": file, "line": 1, "column": 1,
            "message": message, "suggested_fix": fix});
        Box::<dyn std::error::Error>::from(super::diagnostic(&finding, json_mode))
    };
    let mut records = Vec::new();
    for (folder, pictures) in folders {
        if let Some(fault) = thrum_cook::soil_fault(pictures.into_iter()) {
            let fix = "Name each picture for what it is: rock_color.png, rock_normal.png, rock_roughness.png, rock_ao.png or rock_height.png.";
            return Err(refused(folder, fault, fix));
        }
        records.push(json!({"soil": name(folder)?}));
    }
    for file in files.iter().filter(|file| is_map(file)) {
        let path = name(file)?;
        let bytes = fs::read(file)?;
        if let Err(why) = thrum_land::Map::from_png(&bytes) {
            let fix = "Save it as a grey PNG, or give a picture that is no map another ending than .map.png.";
            return Err(refused(file, format!("a map is {why}"), fix));
        }
        let id = &ContentHash::of(&bytes).to_hex()[..32];
        records.push(json!({"map": path.trim_end_matches(ENDING), "file": path, "id": id}));
    }
    Ok(records)
}

/// What the constant of a map is made with, each on a line of its own.
pub(super) fn arguments(record: &Value, map: &str) -> crate::Result<String> {
    let id = record["id"].as_str().ok_or("a map has no hash")?;
    let groups: Vec<&str> = (0..id.len()).step_by(4).map(|at| &id[at..at + 4]).collect();
    let file = record["file"].as_str().ok_or("a map has no file")?;
    let file = format!("../assets/{file}");
    Ok(format!(
        "{map:?},\n0x{},\ninclude_bytes!({file:?})",
        groups.join("_")
    ))
}

/// The catalog as another folder's crate can compile it: with each map where it is, and with what the
/// rules know of the models.
pub(crate) fn placed(catalog: &str, game: &Path) -> String {
    let assets = format!("{:?}", game.join("assets/x").to_string_lossy());
    let assets = assets.trim_end_matches("x\"");
    let world = format!("{:?}", game.join(super::SCENERY).to_string_lossy());
    catalog
        .replace(
            "include_bytes!(\"../assets/",
            &format!("include_bytes!({assets}"),
        )
        .replace(
            "include_bytes!(\"art.world\")",
            &format!("include_bytes!({world})"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two pixels, black and white, as a PNG.
    fn png() -> Vec<u8> {
        let image = image::GrayImage::from_vec(2, 1, vec![0, 255]).expect("two pixels");
        let mut bytes = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("png");
        bytes.into_inner()
    }

    #[test]
    fn the_catalog_names_soils_and_compiles_maps_into_the_game() {
        let game = thrum_test_support::Scratch::new("catalog-ground");
        let assets = game.join("assets");
        fs::create_dir_all(assets.join("soils/rock")).expect("folders");
        fs::write(assets.join("soils/rock/rock_color.png"), png()).expect("colour");
        fs::write(assets.join("mud.map.png"), png()).expect("map");
        let catalog = super::super::asset_catalog(&assets).expect("catalog");
        assert!(
            catalog.contains(
                r#"pub const ROCK: ::thrum::SoilAsset = ::thrum::SoilAsset::new("soils/rock");"#
            ),
            "{catalog}"
        );
        let map = &ContentHash::of(&png()).to_hex()[..32];
        let id: Vec<&str> = (0..8).map(|at| &map[at * 4..][..4]).collect();
        let mud = format!(
            "/// mud.\npub const MUD_MAP: ::thrum::MapAsset = ::thrum::MapAsset::new(\n    \"mud\",\n    \
             0x{},\n    include_bytes!(\"../assets/mud.map.png\"),\n);\n",
            id.join("_")
        );
        assert!(catalog.contains(&mud), "{catalog}");
        let elsewhere = placed(&catalog, game.path());
        let there = format!("include_bytes!({:?})", assets.join("mud.map.png"));
        assert!(elsewhere.contains(&there), "{elsewhere}");

        fs::write(assets.join("soils/rock/rock_albedo.png"), png()).expect("colour");
        let refused = super::super::asset_catalog(&assets).expect_err("two colours");
        assert!(refused.contains("keep one"), "{refused}");
        fs::remove_file(assets.join("soils/rock/rock_albedo.png")).expect("colour");
        fs::write(assets.join("mud.map.png"), b"no picture").expect("map");
        let refused = super::super::asset_catalog(&assets).expect_err("a broken map");
        assert!(
            refused.contains("T0611") && refused.contains("mud.map.png"),
            "{refused}"
        );
    }
}
