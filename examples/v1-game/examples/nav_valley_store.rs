//! The navigation selection's cooked tile store (NAVIGATION WP3.7).
//!
//! `nav_valley_store cook <binding> <store>` is the selection's cook step: it
//! assembles the selection over a forest binding (`valley.json`,
//! `ground.bin`, `river.bin`; see `docs/CAPTURE.md#navigation-selection`)
//! and cooks its tiles, with the gate open and closed, out to the walker's
//! interest radius into a store of its own, beside the valley's terrain
//! store, whose head `valley.json` pins and which it leaves alone.
//!
//! `nav_valley_store walk <binding> [<store>]` runs the reference walk of
//! WP2.1 from the ridge to the riverbank, building every tile, or taking its
//! tiles from the cooked store. Both print JSON;
//! `scripts/nav_conformance.py store` runs them and keeps the record. Times
//! are a tripwire, never a gate.
#![expect(clippy::print_stdout, reason = "a command-line tool prints its record")]

use std::path::{Path, PathBuf};
use std::time::Instant;

use thrum_cook::{CookConfig, Cooker, Durability, Quality, cook_nav_reaching};
use v1_game::navigation::{ALLOWANCE, CookedTiles, NavValley, WalkLog, selection, walker};
use valley_walk_3d::{ValleyWalk, WalkLevels, WalkSettings};

/// A walk that has not arrived by then has failed.
const TICK_LIMIT: u64 = 60 * 300;

fn open(binding: &Path) -> Result<NavValley, Box<dyn std::error::Error>> {
    let manifest = std::fs::read_to_string(binding.join("valley.json"))?;
    let ground = std::fs::read(binding.join("ground.bin"))?;
    let surface = std::fs::read(binding.join("surface.bin")).ok();
    let river = std::fs::read(binding.join("river.bin")).ok();
    let valley = v1_game::ForestValley::open_with_extras(
        &manifest,
        &ground,
        surface.as_deref(),
        river.as_deref(),
    )?;
    Ok(selection(&valley)?)
}

fn settings() -> WalkSettings {
    WalkSettings::walking(&walker(), ALLOWANCE)
}

fn folder_bytes(folder: &Path) -> std::io::Result<u64> {
    let mut total = 0;
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            total += folder_bytes(&entry.path())?;
        } else if kind.is_file() {
            total += entry.metadata()?.len();
        }
    }
    Ok(total)
}

fn cook(binding: &Path, store: &Path) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let valley = open(binding)?;
    // A nav cook reads no source file; the cooker still wants a source folder.
    let source = store.with_extension("source");
    std::fs::create_dir_all(&source)?;
    let start = Instant::now();
    let mut cooker = Cooker::open(CookConfig {
        source: source.clone(),
        store: store.to_owned(),
        profiles: vec![thrum_asset::Profile::Portable],
        quality: Quality::Final,
        durability: Durability::Process,
    })?;
    let report = cook_nav_reaching(
        &mut cooker,
        &[valley.level(false), valley.level(true)],
        &[walker()],
        settings().radius,
    )?;
    let cook_ms = start.elapsed().as_secs_f64() * 1e3;
    drop(cooker);
    let head = report.published.ok_or("the nav cook published nothing")?;
    Ok(serde_json::json!({
        "store": store,
        "root": head.manifest.to_hex(),
        "generation": head.generation,
        "tiles": report.tiles,
        "built": report.built,
        "tile_bytes": report.bytes,
        "store_bytes": folder_bytes(store)?,
        "cook_ms": cook_ms,
        "price_ms": report.price_time.as_secs_f64() * 1e3,
        "build_ms": report.build_time.as_secs_f64() * 1e3,
        "publish_ms": report.publish_time.as_secs_f64() * 1e3,
        "reach": f32::from_bits(settings().radius.to_bits()),
        "levels": ["gate open", "gate closed"],
    }))
}

fn walk(
    binding: &Path,
    store: Option<&Path>,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let valley = open(binding)?;
    let tiles = store.map(CookedTiles::open).transpose()?;
    let levels = WalkLevels {
        open: valley.level(false),
        closed: valley.level(true),
        gate: valley.gate().bounds(),
    };
    let mut walk = ValleyWalk::new(walker(), valley.ridge(), valley.riverbank(), settings());
    let mut log = WalkLog::default();
    let none = thrum_nav::NoStore;
    let reader: &dyn thrum_nav::TileStore = match &tiles {
        Some(tiles) => tiles,
        None => &none,
    };
    while !walk.arrived() && walk.ticks() < TICK_LIMIT {
        log.tick(&mut walk, levels, reader);
    }
    let mut record = log.record(&valley, settings().radius, tiles.as_ref());
    record["from_store"] = tiles.is_some().into();
    Ok(record)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: nav_valley_store cook <binding> <store> | walk <binding> [<store>]";
    let record = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["cook", binding, store] => cook(Path::new(binding), Path::new(store))?,
        ["walk", binding] => walk(Path::new(binding), None)?,
        ["walk", binding, store] => walk(Path::new(binding), Some(&PathBuf::from(store)))?,
        _ => return Err(usage.into()),
    };
    println!("{}", serde_json::to_string_pretty(&record)?);
    Ok(())
}
