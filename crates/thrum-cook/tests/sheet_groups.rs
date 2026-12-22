//! SDK sprite-sheet grouping and packing (GAME-SDK WP100).

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use image::{Rgba, RgbaImage};
use thrum_asset::{
    AssetStore, ProductKind, Profile, SheetKind, SheetProduct,
    layout::{SHEET_GUTTER, SheetFrame},
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "thrum-sheet-groups-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(path.join("assets")).expect("create scratch assets");
        Self(path)
    }

    fn assets(&self) -> PathBuf {
        self.0.join("assets")
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    fn cooker(&self) -> Cooker {
        Cooker::open(CookConfig {
            source: self.assets(),
            store: self.store(),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open cooker")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

#[derive(Clone)]
struct SheetSpec {
    name: String,
    grid: (u32, u32),
    cols: u32,
    rows: u32,
    unit: f32,
    kind: &'static str,
    origin: &'static str,
    frames: Vec<String>,
    clips: Vec<(&'static str, Vec<String>, f32)>,
    tiles: Vec<(&'static str, u32, Option<u32>)>,
    seed: u8,
}

impl SheetSpec {
    fn ron(&self) -> String {
        let frames: Vec<String> = self.frames.iter().map(|f| format!("{f:?}")).collect();
        let clips: Vec<String> = self
            .clips
            .iter()
            .map(|(name, list, fps)| {
                let items: Vec<String> = list.iter().map(|f| format!("{f:?}")).collect();
                format!(
                    "{name:?}: Clip(frames: [{}], fps: {fps:.1})",
                    items.join(", ")
                )
            })
            .collect();
        let tiles: Vec<String> = self
            .tiles
            .iter()
            .map(|(name, fill, top)| match top {
                Some(top) => format!("{name:?}: Tile(fill: {fill}, top: {top})"),
                None => format!("{name:?}: Tile(fill: {fill})"),
            })
            .collect();
        let kind_line = if self.kind == "Pixel" {
            String::new()
        } else {
            format!("    kind: {},\n", self.kind)
        };
        format!(
            "Sheet(\n    grid: ({}, {}),\n    unit: {:.1},\n{kind_line}    origin: {},\n    frames: [{}],\n    clips: {{{}}},\n    tiles: {{{}}},\n)\n",
            self.grid.0,
            self.grid.1,
            self.unit,
            self.origin,
            frames.join(", "),
            clips.join(", "),
            tiles.join(", "),
        )
    }

    fn write_to(&self, assets: &Path) {
        let folder = assets.join(&self.name);
        fs::create_dir_all(&folder).expect("create sheet folder");
        let stem = Path::new(&self.name)
            .file_name()
            .and_then(|s| s.to_str())
            .expect("sheet stem");
        fs::write(folder.join(format!("{stem}.sheet.ron")), self.ron()).expect("write sheet.ron");
        let width = self.grid.0 * self.cols;
        let height = self.grid.1 * self.rows;
        let mut image = RgbaImage::new(width, height);
        for cy in 0..self.rows {
            for cx in 0..self.cols {
                let cell_idx = cy * self.cols + cx;
                for y in 0..self.grid.1 {
                    for x in 0..self.grid.0 {
                        // Leave a 1-px transparent border on non-tile sprites >= 16px so trim is exercised,
                        // and fill tiles completely so tile edge extension is exercised.
                        let is_tile = !self.tiles.is_empty();
                        let on_border = !is_tile
                            && (x == 0 || y == 0 || x + 1 == self.grid.0 || y + 1 == self.grid.1);
                        let pixel = if on_border {
                            Rgba([0, 0, 0, 0])
                        } else {
                            let r = self
                                .seed
                                .wrapping_mul(11)
                                .wrapping_add((cell_idx * 37).to_le_bytes()[0])
                                .wrapping_add((x & 0x1f) as u8);
                            let g = self
                                .seed
                                .wrapping_mul(7)
                                .wrapping_add((y & 0x3f) as u8)
                                .wrapping_add(40);
                            let b = (cell_idx * 53)
                                .wrapping_add(u32::from(self.seed) * 13)
                                .to_le_bytes()[0];
                            Rgba([r, g, b, 255])
                        };
                        image.put_pixel(cx * self.grid.0 + x, cy * self.grid.1 + y, pixel);
                    }
                }
            }
        }
        image
            .save(folder.join(format!("{stem}.png")))
            .expect("write sheet png");
    }
}

/// Build the 24-sheet suite described in WP100.1: cells of 16x16, 16x32, 64x64, 256x32 and
/// 320x180, all three origins, clips and tile sheets.
fn twenty_four_sheets(kind_unit: impl Fn(usize) -> (&'static str, f32)) -> Vec<SheetSpec> {
    let sizes = [
        (16, 16),
        (16, 32),
        (64, 64),
        (256, 32),
        (320, 180),
        (16, 16),
    ];
    let origins = ["Center", "BottomCenter", "TopLeft"];
    (0..24)
        .map(|i| {
            let (kind, unit) = kind_unit(i);
            let grid = sizes[i % sizes.len()];
            let origin = origins[i % origins.len()];
            let is_tile = i % 6 == 5;
            let is_clip = !is_tile && i % 4 == 1;
            let (cols, frames, clips, tiles) = if is_tile {
                (2, vec![], vec![], vec![("brick", 0, Some(1))])
            } else if is_clip {
                (
                    2,
                    vec!["a".into(), "b".into()],
                    vec![("walk", vec!["a".into(), "b".into()], 8.0)],
                    vec![],
                )
            } else {
                (1, vec!["idle".into()], vec![], vec![])
            };
            SheetSpec {
                name: format!("s{i:02}"),
                grid,
                cols,
                rows: 1,
                unit,
                kind,
                origin,
                frames,
                clips,
                tiles,
                seed: u8::try_from(i + 1).expect("24 sheet seeds fit u8"),
            }
        })
        .collect()
}

fn sprite_sheet_products(store: &AssetStore) -> Vec<(String, SheetProduct)> {
    let head = store
        .read_head()
        .expect("read head")
        .expect("published head");
    let manifest = store.load_manifest(&head).expect("load manifest");
    let mut names = BTreeSet::new();
    for entry in manifest.entries() {
        if entry.kind == ProductKind::SpriteSheet {
            names.insert(entry.name.to_owned());
        }
    }
    names
        .into_iter()
        .map(|name| {
            let entry = manifest
                .resolve(&name, &[Profile::Portable])
                .expect("resolve portable sheet");
            let bytes = store.map(&entry.product).expect("map product");
            let product = SheetProduct::open(bytes).expect("open sheet product");
            (name, product)
        })
        .collect()
}

/// Extract the RGBA texels of a frame's packed rectangle including its gutter from mip 0.
fn padded_frame_rgba(product: &SheetProduct, frame: &SheetFrame) -> Vec<[u8; 4]> {
    let ktx = product.texture();
    let mip0 = ktx.level_data(&ktx.levels()[0]);
    let page_w = ktx.levels()[0].width as usize;
    let page_h = ktx.levels()[0].height as usize;
    let page_stride = page_w * page_h * 4;
    let page = &mip0[frame.page as usize * page_stride..(frame.page as usize + 1) * page_stride];
    let x0 = (frame.origin[0] - SHEET_GUTTER) as usize;
    let y0 = (frame.origin[1] - SHEET_GUTTER) as usize;
    let w = (frame.size[0] + 2 * SHEET_GUTTER) as usize;
    let h = (frame.size[1] + 2 * SHEET_GUTTER) as usize;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let idx = ((y0 + y) * page_w + (x0 + x)) * 4;
            out.push([page[idx], page[idx + 1], page[idx + 2], page[idx + 3]]);
        }
    }
    out
}

#[test]
fn sheet_groups_24_sheets_pack_into_one_product_matching_alone() {
    let scratch = Scratch::new("twenty-four");
    let sheets = twenty_four_sheets(|_| ("Pixel", 16.0));
    for sheet in &sheets {
        sheet.write_to(&scratch.assets());
    }

    let mut cooker = scratch.cooker();
    let report = cooker.cook_all().expect("cook 24 sheets");
    assert!(report.failed.is_empty(), "failed: {:?}", report.failed);

    let store = AssetStore::new(scratch.store());
    let products = sprite_sheet_products(&store);
    assert_eq!(
        products.len(),
        1,
        "24 sheets of one kind and unit must cook to one product, got {}",
        products.len()
    );
    let (group_name, grouped) = &products[0];
    assert_eq!(grouped.kind(), SheetKind::Pixel);
    assert_eq!(grouped.density(), 16.0);

    // Verify catalog lists all 24 sheets pointing to the one product.
    let (catalog_json, valid) = thrum_cook::sdk_catalog(&scratch.assets()).expect("sdk catalog");
    assert!(valid, "catalog should be valid: {catalog_json}");
    let records: Vec<serde_json::Value> = serde_json::from_str(&catalog_json).expect("parse json");
    assert_eq!(records.len(), 24);
    for record in &records {
        assert_eq!(record["product"].as_str(), Some(group_name.as_str()));
    }

    let grouped_frames: BTreeMap<&str, &SheetFrame> = grouped.frames().collect();

    // Compare every frame of all 24 sheets against cooking that sheet alone.
    for sheet in &sheets {
        let solo = Scratch::new(&format!("solo-{}", sheet.name));
        sheet.write_to(&solo.assets());
        let mut solo_cooker = solo.cooker();
        let solo_report = solo_cooker.cook_all().expect("cook solo");
        assert!(solo_report.failed.is_empty(), "{:?}", solo_report.failed);
        let solo_store = AssetStore::new(solo.store());
        let solo_products = sprite_sheet_products(&solo_store);
        assert_eq!(solo_products.len(), 1);
        let (_, solo_sheet) = &solo_products[0];

        for (frame_name, solo_frame) in solo_sheet.frames() {
            let grouped_frame = grouped_frames
                .get(frame_name)
                .copied()
                .unwrap_or_else(|| panic!("missing frame {frame_name} in grouped product"));

            assert_eq!(grouped_frame.trim, solo_frame.trim, "{frame_name} trim");
            assert_eq!(grouped_frame.size, solo_frame.size, "{frame_name} size");
            assert_eq!(
                grouped_frame.source_size, solo_frame.source_size,
                "{frame_name} source_size"
            );
            assert_eq!(grouped_frame.pivot, solo_frame.pivot, "{frame_name} pivot");
            assert_eq!(grouped_frame.tile, solo_frame.tile, "{frame_name} tile");

            let solo_px = padded_frame_rgba(solo_sheet, solo_frame);
            let grouped_px = padded_frame_rgba(grouped, grouped_frame);
            assert_eq!(
                grouped_px, solo_px,
                "{frame_name}: packed texels and gutter must match solo cook"
            );
        }
    }
}

#[test]
fn sheet_groups_two_kinds_and_two_units_cook_to_four_products() {
    let scratch = Scratch::new("four-groups");
    let sheets = twenty_four_sheets(|i| {
        let kind = if i < 12 { "Pixel" } else { "Smooth" };
        let unit = if i % 2 == 0 { 16.0 } else { 32.0 };
        (kind, unit)
    });
    for sheet in &sheets {
        sheet.write_to(&scratch.assets());
    }

    let mut cooker = scratch.cooker();
    let report = cooker.cook_all().expect("cook 4 groups");
    assert!(report.failed.is_empty(), "{:?}", report.failed);

    let store = AssetStore::new(scratch.store());
    let products = sprite_sheet_products(&store);
    assert_eq!(
        products.len(),
        4,
        "2 kinds x 2 units must cook to 4 products, got {}",
        products.len()
    );
    let mut kinds_and_units = BTreeSet::new();
    for (_, product) in &products {
        let kind = u8::from(product.kind() == SheetKind::Smooth);
        kinds_and_units.insert((kind, product.density().to_bits()));
    }
    assert_eq!(
        kinds_and_units,
        BTreeSet::from([
            (0, 16.0_f32.to_bits()),
            (0, 32.0_f32.to_bits()),
            (1, 16.0_f32.to_bits()),
            (1, 32.0_f32.to_bits()),
        ])
    );
}

#[test]
fn sheet_groups_page_limit_splits_into_two_products_of_one_kind_and_unit() {
    let scratch = Scratch::new("split-limit");
    // Four 256x256 tile sheets of Pixel, unit 16: each frame padded is 264x264.
    // Two fit in 528x264x4 = 557,568 bytes; four take 1056x264x4 = 1,115,136 bytes.
    // With a 600,000-byte cooker limit, they must split into two products of the same kind & unit.
    for i in 0_u8..4 {
        let spec = SheetSpec {
            name: format!("big{i:02}"),
            grid: (256, 256),
            cols: 1,
            rows: 1,
            unit: 16.0,
            kind: "Pixel",
            origin: "Center",
            frames: vec![],
            clips: vec![],
            tiles: vec![("fill", 0, None)],
            seed: i + 1,
        };
        spec.write_to(&scratch.assets());
    }

    let mut cooker = scratch.cooker();
    cooker.set_sheet_byte_limit(600_000);
    let report = cooker.cook_all().expect("cook split sheets");
    assert!(report.failed.is_empty(), "{:?}", report.failed);

    let store = AssetStore::new(scratch.store());
    let products = sprite_sheet_products(&store);
    assert_eq!(
        products.len(),
        2,
        "sheets passing cooker size limit must split into 2 products, got {}",
        products.len()
    );
    let mut seen_frames = BTreeSet::new();
    for (_, product) in &products {
        assert_eq!(product.kind(), SheetKind::Pixel);
        assert_eq!(product.density(), 16.0);
        for (frame_name, _) in product.frames() {
            seen_frames.insert(frame_name.to_owned());
        }
    }
    assert_eq!(
        seen_frames,
        BTreeSet::from([
            "big00/tile.0".to_owned(),
            "big01/tile.0".to_owned(),
            "big02/tile.0".to_owned(),
            "big03/tile.0".to_owned(),
        ])
    );
}

#[test]
fn sheet_groups_changed_image_recooks_its_group_and_keeps_catalog() {
    let scratch = Scratch::new("incremental");
    let sheets = twenty_four_sheets(|i| {
        let kind = if i < 12 { "Pixel" } else { "Smooth" };
        let unit = if i % 2 == 0 { 16.0 } else { 32.0 };
        (kind, unit)
    });
    for sheet in &sheets {
        sheet.write_to(&scratch.assets());
    }

    let mut cooker = scratch.cooker();
    let first = cooker.cook_all().expect("first cook");
    assert!(first.failed.is_empty(), "failures: {:?}", first.failed);
    let (catalog_before, valid_before) =
        thrum_cook::sdk_catalog(&scratch.assets()).expect("catalog before");
    assert!(valid_before);

    let store = AssetStore::new(scratch.store());
    let head_before = store.read_head().expect("head").expect("published");
    let manifest_before = store.load_manifest(&head_before).expect("manifest");
    let hashes_before: BTreeMap<String, thrum_asset::ContentHash> = manifest_before
        .entries()
        .filter(|e| e.kind == ProductKind::SpriteSheet)
        .map(|e| (e.name.to_owned(), e.product))
        .collect();
    assert_eq!(hashes_before.len(), 4);

    // Modify one pixel of s00 (Pixel, unit 16.0).
    let png_path = scratch.assets().join("s00/s00.png");
    let mut img = image::open(&png_path).expect("open s00.png").into_rgba8();
    img.put_pixel(4, 4, Rgba([250, 10, 200, 255]));
    img.save(&png_path).expect("save modified s00.png");

    let second = cooker
        .cook_changed(&[png_path])
        .expect("cook changed image");
    assert!(second.failed.is_empty(), "{:?}", second.failed);
    assert_eq!(
        second.cooked, 1,
        "only the changed sheet's group should recook"
    );
    assert_eq!(
        second.reused, 3,
        "the other 3 groups should be reused from cache"
    );

    let (catalog_after, valid_after) =
        thrum_cook::sdk_catalog(&scratch.assets()).expect("catalog after");
    assert!(valid_after);
    assert_eq!(
        catalog_before, catalog_after,
        "changing an image must leave the catalog unchanged"
    );

    let head_after = store.read_head().expect("head after").expect("published");
    let manifest_after = store.load_manifest(&head_after).expect("manifest after");
    let hashes_after: BTreeMap<String, thrum_asset::ContentHash> = manifest_after
        .entries()
        .filter(|e| e.kind == ProductKind::SpriteSheet)
        .map(|e| (e.name.to_owned(), e.product))
        .collect();
    let changed: Vec<&String> = hashes_before
        .iter()
        .filter(|(name, hash)| hashes_after.get(*name) != Some(*hash))
        .map(|(name, _)| name)
        .collect();
    assert_eq!(changed.len(), 1, "exactly one group product must change");
}
