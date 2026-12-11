//! One release run of the navigation selection's cost record (NAVIGATION
//! WP2.5): three tiles' admitted cost, cells and five build-step times; the
//! walker's waits for tiles at walking and running pace under the chosen
//! allowance; and 2,000 path questions at each of three ranges. Prints JSON;
//! `scripts/nav_conformance.py costs` runs it twice and keeps the record.
//! Times are a tripwire, never a gate.
#![expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "nanosecond counts and small tallies reported as numbers"
)]
#![expect(clippy::print_stdout, reason = "a command-line tool prints its record")]

use std::time::Instant;

use thrum_core::profile::Number;
use thrum_nav::{BuildStep, NavMesh, PathOutcome, TileBuilder};
use thrum_sim3d::Vector3;
use v1_game::navigation::{NavValley, SolidBox, ValleyCrop, walker};
use valley_walk_3d::{ValleyWalk, WalkLevels, WalkSettings};

/// The per-tick allowance the selection uses, in admitted cost.
const ALLOWANCE: u64 = 12_000;
const BUILDS: usize = 21;
const QUESTIONS: usize = 2_000;

fn median(mut values: Vec<u128>) -> u128 {
    values.sort_unstable();
    values[values.len() / 2]
}

fn tile_with_most(valley: &NavValley, solids: &[SolidBox]) -> [i32; 2] {
    let agent = walker();
    let mut counts = std::collections::BTreeMap::new();
    for solid in solids {
        *counts
            .entry(agent.tile_of(solid.center.x, solid.center.z))
            .or_insert(0_usize) += 1;
    }
    let _ = valley;
    counts
        .into_iter()
        .max_by_key(|(coord, count)| (*count, std::cmp::Reverse(*coord)))
        .map(|(coord, _)| coord)
        .expect("solids")
}

fn tile_row(valley: &NavValley, name: &str, coord: [i32; 2]) -> serde_json::Value {
    let agent = walker();
    let level = valley.level(false);
    let mut mesh = NavMesh::new(agent);
    let price = mesh.price(level, coord);
    let mut builder = TileBuilder::default();
    let mut steps: Vec<Vec<u128>> = vec![Vec::new(); BuildStep::ALL.len()];
    let mut totals = Vec::new();
    let mut counts = None;
    for _ in 0..BUILDS {
        let start = Instant::now();
        let mut last = start;
        let mut index = 0;
        let (_, built) = builder.build_stepped(level, &agent, coord, &mut |step| {
            let now = Instant::now();
            debug_assert_eq!(step, BuildStep::ALL[index]);
            steps[index].push((now - last).as_nanos());
            last = now;
            index += 1;
        });
        totals.push(start.elapsed().as_nanos());
        counts = Some(built);
    }
    let counts = counts.expect("built");
    let names = ["rasterise", "walkable", "erode", "outline", "polygons"];
    let step_ms: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .zip(steps)
        .map(|(name, values)| ((*name).to_owned(), (median(values) as f64 / 1e6).into()))
        .collect();
    serde_json::json!({
        "tile": name,
        "coord": coord,
        "admitted_cost": price.cost,
        "primitives": price.primitives,
        "cells": counts.cells,
        "open_spans": counts.open_spans,
        "step_ms": step_ms,
        "total_ms": median(totals) as f64 / 1e6,
        "builds": BUILDS,
    })
}

fn waits(valley: &NavValley, pace: &str) -> serde_json::Value {
    let agent = walker();
    let settings = if pace == "walking" {
        WalkSettings::walking(&agent, ALLOWANCE)
    } else {
        WalkSettings::running(&agent, ALLOWANCE)
    };
    let levels = WalkLevels {
        open: valley.level(false),
        closed: valley.level(true),
        gate: valley.gate().bounds(),
    };
    let mut walk = ValleyWalk::new(agent, valley.ridge(), valley.riverbank(), settings);
    let (mut waited, mut built, mut longest_queue) = (0_u64, 0_usize, 0_usize);
    while !walk.arrived() && walk.ticks() < 60 * 300 {
        let report = walk.tick(levels, |jobs, build| jobs.iter_mut().for_each(build));
        waited += u64::from(report.waited);
        built += report.built;
        longest_queue = longest_queue.max(report.queued);
    }
    serde_json::json!({
        "pace": pace,
        "metres_per_tick": f32::from_bits(settings.stride.to_bits()),
        "arrived": walk.arrived(),
        "ticks": walk.ticks(),
        "wait_ticks": waited,
        "tiles_built": built,
        "tiles_usable_at_end": walk.mesh().state().usable(),
        "longest_queue": longest_queue,
    })
}

/// A fixed sequence of whole numbers for picking question ends.
struct Picks(u64);

impl Picks {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

fn questions(valley: &NavValley) -> Vec<serde_json::Value> {
    let mesh = NavMesh::build_whole(valley.level(false), walker(), &mut TileBuilder::default());
    // Points on the mesh: each polygon's first corner, nudged to its middle.
    let mut points = Vec::new();
    for tile in mesh.tiles() {
        let coords = [tile.coord, tile.coord];
        for polygon in mesh.overlay(coords[0], coords[1], None).polygons {
            let count = Number::from_i32(i32::try_from(polygon.corners.len()).expect("corners"));
            let sum = polygon
                .corners
                .iter()
                .fold(Vector3::ZERO, |sum, corner| sum + *corner);
            points.push(sum / count);
        }
    }
    let flat = |a: Vector3, b: Vector3| {
        let (dx, dz) = (
            f32::from_bits((b.x - a.x).to_bits()),
            f32::from_bits((b.z - a.z).to_bits()),
        );
        (dx * dx + dz * dz).sqrt()
    };
    let reachable: Vec<Vector3> = points
        .iter()
        .copied()
        .filter(|p| mesh.reachable(valley.riverbank(), *p))
        .collect();
    let mut out = Vec::new();
    for (range, low, high) in [
        ("short", 2.0_f32, 10.0_f32),
        ("middle", 10.0, 30.0),
        ("valley_long", 50.0, 1e9),
    ] {
        let mut picks = Picks(0x6e61_7620 ^ u64::from(low.to_bits()));
        let mut pairs = Vec::with_capacity(QUESTIONS);
        while pairs.len() < QUESTIONS {
            let a = reachable[(picks.next() as usize) % reachable.len()];
            let b = reachable[(picks.next() as usize) % reachable.len()];
            let d = flat(a, b);
            if d >= low && d < high {
                pairs.push((a, b));
            }
        }
        // Warm the caches with a tenth of the questions, asked both ways.
        for (a, b) in pairs.iter().take(QUESTIONS / 10) {
            drop(mesh.long_path(*a, *b, 65_536));
            drop(mesh.path(*a, *b, 65_536));
        }
        let start = Instant::now();
        let answers: Vec<_> = pairs
            .iter()
            .map(|(a, b)| mesh.long_path(*a, *b, 65_536))
            .collect();
        let elapsed = start.elapsed().as_nanos();
        let visited: Vec<usize> = answers
            .iter()
            .map(|p| p.as_ref().map_or(0, |p| p.visited))
            .collect();
        let complete = answers
            .iter()
            .filter(|p| {
                p.as_ref()
                    .is_some_and(|p| p.outcome == PathOutcome::Complete)
            })
            .count();
        let start = Instant::now();
        let fine: Vec<_> = pairs
            .iter()
            .map(|(a, b)| mesh.path(*a, *b, 65_536))
            .collect();
        let fine_elapsed = start.elapsed().as_nanos();
        let fine_visited: usize = fine
            .iter()
            .map(|p| p.as_ref().map_or(0, |p| p.visited))
            .sum();
        let mut sorted = visited.clone();
        sorted.sort_unstable();
        out.push(serde_json::json!({
            "range": range,
            "metres": [low, if high > 1e8 { serde_json::Value::Null } else { high.into() }],
            "questions": QUESTIONS,
            "complete": complete,
            "visited_total": visited.iter().sum::<usize>(),
            "visited_mean": visited.iter().sum::<usize>() as f64 / QUESTIONS as f64,
            "visited_median": sorted[QUESTIONS / 2],
            "visited_max": sorted[QUESTIONS - 1],
            "tick_ms": elapsed as f64 / 1e6,
            "without_coarse_graph": {
                "visited_mean": fine_visited as f64 / QUESTIONS as f64,
                "tick_ms": fine_elapsed as f64 / 1e6,
            },
        }));
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/navigation").to_owned()
    });
    let valley = ValleyCrop::read(std::path::Path::new(&folder))?.selection()?;
    let agent = walker();
    let open = agent.tile_of(Number::from_i32(24), Number::from_i32(-30));
    let tiles = vec![
        tile_row(&valley, "open_ground", open),
        tile_row(
            &valley,
            "post_stand",
            tile_with_most(&valley, valley.posts()),
        ),
        tile_row(
            &valley,
            "boulder_bank",
            tile_with_most(&valley, valley.boulders()),
        ),
    ];
    let record = serde_json::json!({
        "tiles": tiles,
        "allowance": ALLOWANCE,
        "waits": [waits(&valley, "walking"), waits(&valley, "running")],
        "questions": questions(&valley),
    });
    println!("{}", serde_json::to_string_pretty(&record)?);
    Ok(())
}
