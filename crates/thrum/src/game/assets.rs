use std::{collections::BTreeMap, path::PathBuf};

use serde::Deserialize;

use crate::{
    ClipAsset, Error, Result, Sprite, SpriteAsset,
    data::{Stored, schema_id},
    prefab::Prepared,
    rule::access::Column,
};

use super::{RulesModule, TestGame};

#[derive(Default)]
pub(super) struct Assets {
    pub(super) sheets: Vec<String>,
    pub(super) frames: BTreeMap<u128, Frame>,
    pub(super) clips: BTreeMap<u128, Clip>,
    pub(super) tiles: BTreeMap<String, BTreeMap<String, Tile>>,
    pub(super) store: Option<PathBuf>,
}

#[derive(Clone)]
pub(super) struct Frame {
    pub(super) sheet: usize,
    pub(super) name: String,
}

pub(super) struct Clip {
    pub(super) frames: Vec<Frame>,
    pub(super) fps: f32,
}

pub(super) struct Tile {
    pub(super) fill: Frame,
    pub(super) top: Option<Frame>,
}

#[derive(Deserialize)]
struct SheetDescription {
    sheet: String,
    frames: Vec<String>,
    clips: BTreeMap<String, ClipDescription>,
    tiles: BTreeMap<String, TileDescription>,
    cells: BTreeMap<u32, String>,
}

#[derive(Deserialize)]
struct ClipDescription {
    frames: Vec<String>,
    fps: f32,
}

#[derive(Deserialize)]
struct TileDescription {
    fill: u32,
    top: Option<u32>,
}

impl Assets {
    pub(super) fn load(module: RulesModule) -> Result<Self> {
        let folder = build_folder(module.package(), module.store());
        let store = store(folder.as_deref());
        let local =
            folder.and_then(|folder| std::fs::read_to_string(folder.join("catalog.json")).ok());
        let Some(raw) = module.assets().or(local.as_deref()) else {
            return Ok(Self::default());
        };
        let records: Vec<SheetDescription> = serde_json::from_str(raw)
            .map_err(|error| Error::invalid("asset catalog", error.to_string()))?;
        if records.is_empty() {
            return Ok(Self::default());
        }
        let mut assets = Self {
            store,
            ..Self::default()
        };
        for description in records {
            let ordinal = assets.sheets.len();
            let sheet = description.sheet;
            let frame = |name: String| Frame {
                sheet: ordinal,
                name,
            };
            let id = |name: &str| schema_id(&format!("{sheet}/{name}"), &[]);
            for name in description.frames {
                assets.frames.insert(id(&name), frame(name));
            }
            for (name, clip) in description.clips {
                assets.clips.insert(
                    id(&name),
                    Clip {
                        frames: clip.frames.into_iter().map(frame).collect(),
                        fps: clip.fps,
                    },
                );
            }
            let mut tiles = BTreeMap::new();
            for (name, tile) in description.tiles {
                let cell = |index: u32| {
                    description
                        .cells
                        .get(&index)
                        .cloned()
                        .map(frame)
                        .ok_or_else(|| Error::invalid(&sheet, format!("missing tile cell {index}")))
                };
                tiles.insert(
                    name,
                    Tile {
                        fill: cell(tile.fill)?,
                        top: tile.top.map(cell).transpose()?,
                    },
                );
            }
            assets.tiles.insert(sheet.clone(), tiles);
            assets.sheets.push(sheet);
        }
        Ok(assets)
    }

    pub(super) fn verify(&self, game: &TestGame) -> Result {
        for prefab in game.authority.program.prefabs.entries() {
            self.prefab(prefab)?;
        }
        if let Some(page) = game.runtime.latest() {
            let mut result = Ok(());
            page.visit(|handle, identity| {
                if result.is_ok()
                    && let Some(sprite) = page.component::<Stored<Sprite>>(handle)
                {
                    result = self.sprite(&sprite.0, &format!("entity {}", identity.0));
                }
            });
            result?;
        }
        if !self.sheets.is_empty() && !available(self.store.as_ref()) {
            return Err(missing_store());
        }
        Ok(())
    }

    fn prefab(&self, prefab: &Prepared) -> Result {
        if let Some(sprite) = prefab
            .field(Column::of::<Sprite>())
            .and_then(|field| field.read().downcast_ref::<Sprite>())
        {
            self.sprite(sprite, &format!("prefab {}", prefab.name()))?;
        }
        for child in &prefab.children {
            self.prefab(&child.value)?;
        }
        Ok(())
    }

    fn sprite(&self, sprite: &Sprite, owner: &str) -> Result {
        if self.sheets.is_empty() && !available(self.store.as_ref()) {
            return Err(missing_store());
        }
        if !self.frames.contains_key(&sprite.asset.id) {
            return Err(missing(owner, sprite.asset));
        }
        if let Some(clip) = sprite.clip
            && !self.clips.contains_key(&clip.id)
        {
            return Err(missing_clip(owner, clip));
        }
        Ok(())
    }
}

fn missing_store() -> Error {
    Error::refused(
        "T0613",
        "cooked asset store",
        "there is no cooked store for this game",
        "Run cargo play to cook the authored assets and write the catalog.",
    )
}

fn missing(owner: &str, asset: SpriteAsset) -> Error {
    Error::refused(
        "T0614",
        owner,
        format!(
            "missing sprite asset {}",
            asset.label.unwrap_or("(unnamed)")
        ),
        "Use the generated asset catalog or correct the sheet and run cargo play.",
    )
}

fn missing_clip(owner: &str, asset: ClipAsset) -> Error {
    Error::refused(
        "T0614",
        owner,
        format!("missing clip asset {}", asset.label.unwrap_or("(unnamed)")),
        "Use the generated asset catalog or correct the sheet and run cargo play.",
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn build_folder(package: &str, store: Option<&str>) -> Option<PathBuf> {
    if let Some(store) = store {
        return PathBuf::from(store)
            .parent()
            .map(std::path::Path::to_path_buf);
    }
    let executable = std::env::current_exe().ok()?;
    executable
        .ancestors()
        .map(|directory| directory.join("sdk").join(package))
        .find(|directory| directory.join("catalog.json").is_file())
}

#[cfg(target_arch = "wasm32")]
fn build_folder(_: &str, _: Option<&str>) -> Option<PathBuf> {
    None
}

fn store(folder: Option<&std::path::Path>) -> Option<PathBuf> {
    folder
        .map(|folder| folder.join("store"))
        .filter(|store| store.join("HEAD").is_file())
}

#[cfg(not(target_arch = "wasm32"))]
fn available(store: Option<&PathBuf>) -> bool {
    store.is_some()
}

#[cfg(target_arch = "wasm32")]
fn available(_: Option<&PathBuf>) -> bool {
    true
}
