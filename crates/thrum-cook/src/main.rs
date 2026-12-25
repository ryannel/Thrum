//! `thrum-cook`: authoring command line for the G5 content-addressed loop.
//!
//! - `thrum-cook demo <source>` writes the deterministic demo sources;
//! - `thrum-cook cook <source> <store> [--final] [--json]` runs one incremental cycle and exits
//!   unsuccessfully after reporting any assets that failed;
//! - `thrum-cook read-publication <store>` reads HEAD and its manifest without changing the store;
//! - `thrum-cook release-folder <description> <scene> <output> [--store <store>]` writes a scene and
//!   its page as static files, from the folder `./dev scene <folder> --web` or another build bound;
//! - `thrum-cook metallib <stage> <blob>` compiles one Metal stage (macOS);
//! - `thrum-cook watch <source> <store> [--serve <address> [--allow-origin <origin>]...]` cooks
//!   on every change and optionally serves the store over HTTP (use a loopback address unless
//!   exposure is intended). Pages on loopback may read it; a page from another device needs its
//!   exact origin listed with `--allow-origin`.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use thrum_asset::{AssetStore, Profile};
use thrum_cook::{
    AllowedOrigins, CookConfig, CookReport, Cooker, DevServer, Durability, Publications, Quality,
    ReleaseConfig, demo, watch,
};

const USAGE: &str = "usage: thrum-cook demo <source> | cook <source> <store> [--final] [--json] | read-publication <store> | release-folder <description> <scene> <output> [--store <store>] | metallib <stage> <blob> | watch <source> <store> [--serve <address> [--allow-origin <origin>]...]";

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |index: usize| args.get(index).map(PathBuf::from).ok_or(USAGE);
    let flag = |name: &str| args.iter().position(|value| value == name);
    let config = || -> Result<CookConfig, &'static str> {
        Ok(CookConfig {
            source: arg(1)?,
            store: arg(2)?,
            profiles: Profile::ALL.to_vec(),
            quality: if flag("--final").is_some() {
                Quality::Final
            } else {
                Quality::Fast
            },
            durability: Durability::Process,
        })
    };
    let mut out = std::io::stdout().lock();
    match args.first().map(String::as_str) {
        Some("demo") => {
            let source = arg(1)?;
            thrum_cook::fs::create_dir_all(source.join("meshes"))?;
            thrum_cook::fs::create_dir_all(source.join("textures"))?;
            demo::write_grid_gltf(&source.join("meshes"), "terrain", 64, 0.3)?;
            demo::write_checker_png(&source.join("textures/checker.png"), 256, [200, 60, 40])?;
            demo::write_cloud_volume(&source.join("cloud.tvol"), 64, 1)?;
            writeln!(out, "demo sources written to {}", source.display())?;
        }
        Some("sdk-catalog") => {
            let (catalog, valid) = thrum_cook::sdk_catalog(&arg(1)?)?;
            writeln!(out, "{catalog}")?;
            if !valid {
                out.flush()?;
                return Ok(ExitCode::FAILURE);
            }
        }
        Some("cook") => {
            let mut cooker = Cooker::open(config()?)?;
            let report = cooker.cook_all()?;
            let status = if report.failed.is_empty() {
                "success"
            } else if report.published.is_some() {
                "partial"
            } else {
                "failed"
            };
            if args.iter().skip(3).any(|arg| arg == "--json") {
                write_result(&mut out, &report, status)?;
            } else {
                describe(&mut out, &report)?;
            }
            out.flush()?;
            if status != "success" {
                return Ok(ExitCode::FAILURE);
            }
        }
        Some("read-publication") if args.len() == 2 => {
            let store = AssetStore::new(arg(1)?);
            let head = store.read_head()?.ok_or("store has no publication")?;
            let manifest = store.load_manifest(&head)?;
            writeln!(
                out,
                "{} {} {}",
                head.generation,
                head.manifest.to_hex(),
                manifest.entries().count(),
            )?;
        }
        Some("release-folder") => {
            let output = arg(3)?;
            let made = thrum_cook::release_folder(&ReleaseConfig {
                description: arg(1)?,
                scene: arg(2)?,
                store: match flag("--store") {
                    Some(index) => Some(arg(index + 1)?),
                    None => None,
                },
                output: output.clone(),
            });
            let report = match made {
                Ok(report) => report,
                Err(error) => {
                    writeln!(std::io::stderr(), "{error}")?;
                    return Ok(ExitCode::FAILURE);
                }
            };
            writeln!(
                out,
                "release folder {}: {} bytes to start, {} later",
                output.display(),
                report.start,
                report.later
            )?;
        }
        #[cfg(target_os = "macos")]
        Some("metallib") if args.len() == 3 => {
            thrum_cook::metallib::cook_keyed_stage(&arg(1)?, &arg(2)?)?;
        }
        Some("watch") => {
            let config = config()?;
            let publications = Arc::new(Publications::default());
            let _server = match flag("--serve").and_then(|index| args.get(index + 1)) {
                Some(address) => {
                    let origins = AllowedOrigins::parse(
                        args.windows(2)
                            .filter(|pair| pair[0] == "--allow-origin")
                            .map(|pair| pair[1].as_str()),
                    )
                    .map_err(std::io::Error::other)?;
                    let server = DevServer::start_allowing(
                        address,
                        AssetStore::new(&config.store),
                        Arc::clone(&publications),
                        origins,
                    )?;
                    writeln!(out, "serving http://{}", server.address())?;
                    Some(server)
                }
                None => None,
            };
            let source = config.source.clone();
            let mut cooker = Cooker::open(config)?;
            publications.announce(cooker.generation());
            let stop = AtomicBool::new(false);
            watch(&mut cooker, &source, &stop, |event| {
                let mut out = std::io::stdout().lock();
                match &event.report {
                    Ok(report) => {
                        if let Some(head) = report.published {
                            publications.announce(head.generation);
                        }
                        describe(&mut out, report).ok();
                        writeln!(
                            out,
                            "  {} paths, event to publish {:?}",
                            event.paths,
                            event.first_event.elapsed()
                        )
                        .ok();
                    }
                    Err(error) => {
                        writeln!(out, "cycle failed: {error}").ok();
                    }
                }
            })?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(ExitCode::SUCCESS)
}

fn describe(out: &mut impl Write, report: &CookReport) -> std::io::Result<()> {
    writeln!(
        out,
        "scan {:?} (reused {} hashed {} unstable {}), cooked {} reused {} in {:?}, publish {:?} -> {}",
        report.scan_time,
        report.scan.reused,
        report.scan.hashed,
        report.scan.unstable,
        report.cooked,
        report.reused,
        report.cook_time,
        report.publish_time,
        report.published.map_or_else(
            || "unchanged".to_owned(),
            |head| format!("generation {}", head.generation)
        ),
    )?;
    for anim in &report.animations {
        if anim.dropped_skin_influences > 0 || anim.axis_conversion.is_some() {
            writeln!(
                out,
                "  animation {}: dropped_influences={} max_dropped_weight={:.4} axis_conversion={}",
                anim.asset,
                anim.dropped_skin_influences,
                anim.max_dropped_skin_weight,
                anim.axis_conversion.as_deref().unwrap_or("none"),
            )?;
        }
    }
    for (asset, reason) in &report.failed {
        writeln!(out, "  failed {asset}: {reason}")?;
    }
    for (asset, profile, reason) in &report.refused {
        writeln!(out, "  refused {asset} ({}): {reason}", profile.name())?;
    }
    for (asset, note) in &report.notes {
        writeln!(out, "  note {asset}: {note}")?;
    }
    Ok(())
}

fn write_result(out: &mut impl Write, report: &CookReport, status: &str) -> std::io::Result<()> {
    use serde_json::json;

    let failed = report
        .failed
        .iter()
        .map(|(asset, reason)| json!({"asset": asset, "reason": reason}))
        .collect::<Vec<_>>();
    let refused = report.refused.iter().map(|(asset, profile, reason)| {
        json!({"asset": asset, "profile": profile.name(), "reason": reason})
    }).collect::<Vec<_>>();
    let animations = report
        .animations
        .iter()
        .map(|anim| {
            json!({
                "asset": anim.asset,
                "dropped_skin_influences": anim.dropped_skin_influences,
                "max_dropped_skin_weight": anim.max_dropped_skin_weight,
                "axis_conversion": anim.axis_conversion,
            })
        })
        .collect::<Vec<_>>();
    let notes = report
        .notes
        .iter()
        .map(|(asset, note)| json!({"asset": asset, "note": note}))
        .collect::<Vec<_>>();
    let published = report
        .published
        .map(|head| json!({"generation": head.generation, "manifest": head.manifest.to_hex()}));
    let result = json!({
        "version": 1,
        "status": status,
        "failed": failed,
        "refused": refused,
        "animations": animations,
        "notes": notes,
        "published": published,
    });
    writeln!(out, "{result}")
}
