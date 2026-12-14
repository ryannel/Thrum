//! One release run of the route cost record: 2,000
//! routes on the navigation selection's mesh, with goals at short, middle
//! and valley-long range, all set on one tick and later all given a new goal
//! on one tick, under several per-tick allowances. For each allowance it
//! prints every tick's searches run and served, routes left waiting, polygon
//! visits, coarse settlements and tile edges worked, the ticks until every route has its path, and the time the
//! route pass took on ticks that served searches and on ticks that served
//! none. `scripts/nav_conformance.py routes` runs it and keeps the record.
//! Times are a tripwire, never a gate.
#![expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "nanosecond counts and small tallies reported as numbers"
)]
#![expect(clippy::print_stdout, reason = "a command-line tool prints its record")]

use std::time::Instant;

use thrum_core::{StableId, profile::Number};
use thrum_nav::{NavMesh, RouteRequest, RouteSearch, TileBuilder};
use thrum_sim3d::Vector3;
use v1_game::navigation::{NavValley, ValleyCrop, walker};

const ROUTES: usize = 2_000;
/// Per-tick allowances, in polygon visits plus coarse nodes settled.
const ALLOWANCES: [u64; 5] = [2_000, 4_000, 8_000, 32_000, 128_000];
/// Ticks run after every route has its path, to time passes that serve none.
const IDLE_TICKS: usize = 16;
const RANGES: [(&str, f32, f32); 3] = [
    ("short", 2.0, 10.0),
    ("middle", 10.0, 30.0),
    ("valley_long", 50.0, 1e9),
];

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

fn flat(a: Vector3, b: Vector3) -> f32 {
    let (dx, dz) = (
        f32::from_bits((b.x - a.x).to_bits()),
        f32::from_bits((b.z - a.z).to_bits()),
    );
    (dx * dx + dz * dz).sqrt()
}

/// Polygon middles of the mesh that the riverbank reaches.
fn points(valley: &NavValley, mesh: &NavMesh) -> Vec<Vector3> {
    let mut points = Vec::new();
    for tile in mesh.tiles() {
        for polygon in mesh.overlay(tile.coord, tile.coord, None).polygons {
            let count = Number::from_i32(i32::try_from(polygon.corners.len()).expect("corners"));
            let sum = polygon
                .corners
                .iter()
                .fold(Vector3::ZERO, |sum, corner| sum + *corner);
            points.push(sum / count);
        }
    }
    points
        .into_iter()
        .filter(|p| mesh.reachable(valley.riverbank(), *p))
        .collect()
}

/// Each route's start, its first goal and its second goal, each goal in the
/// route's range of its start; the ranges take turns.
fn routes(points: &[Vector3]) -> Vec<(&'static str, Vector3, Vector3, Vector3)> {
    let mut picks = Picks(0x726f_7574_6573);
    let mut pick_in = |start: Vector3, low: f32, high: f32| loop {
        let goal = points[(picks.next() as usize) % points.len()];
        let d = flat(start, goal);
        if d >= low && d < high {
            return goal;
        }
    };
    let mut out = Vec::with_capacity(ROUTES);
    let mut starts = Picks(0x7374_6172_7473);
    for index in 0..ROUTES {
        let (range, low, high) = RANGES[index % RANGES.len()];
        let start = points[(starts.next() as usize) % points.len()];
        let first = pick_in(start, low, high);
        // The new goal moves by more than the route's tolerance, so every
        // route searches again.
        let second = loop {
            let second = pick_in(start, low, high);
            if flat(first, second) > 2.0 {
                break second;
            }
        };
        out.push((range, start, first, second));
    }
    out
}

fn id(index: usize) -> StableId {
    StableId(u128::try_from(index).unwrap_or(0) + 1)
}

/// Searches split over scoped threads, one chunk per worker.
fn workers(jobs: &mut [RouteSearch], run: &(dyn Fn(&mut RouteSearch) + Sync), count: usize) {
    if jobs.len() < 2 || count < 2 {
        jobs.iter_mut().for_each(run);
        return;
    }
    let size = jobs.len().div_ceil(count);
    std::thread::scope(|scope| {
        for chunk in jobs.chunks_mut(size) {
            scope.spawn(move || chunk.iter_mut().for_each(run));
        }
    });
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// Run route passes until every route that wants a search has its path,
/// then a few more that serve none.
fn phase(
    mesh: &mut NavMesh,
    starts: &[Vector3],
    allowance: u64,
    count: usize,
    name: &str,
) -> serde_json::Value {
    let place = |who: StableId| {
        usize::try_from(who.0)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| starts.get(i).copied())
    };
    let mut per_tick = Vec::new();
    let (mut serving, mut idle) = (Vec::new(), Vec::new());
    let mut until = None;
    let mut tick = 0_usize;
    let mut quiet = 0;
    while quiet < IDLE_TICKS {
        tick += 1;
        assert!(tick < 100_000, "the routes were never all served");
        let edges = mesh.coarse_edges_worked();
        let begun = Instant::now();
        let report = mesh.route_pass(&place, allowance, |jobs, run| workers(jobs, run, count));
        let ms = begun.elapsed().as_nanos() as f64 / 1e6;
        if report.served > 0 {
            serving.push(ms);
        } else {
            idle.push(ms);
        }
        per_tick.push(serde_json::json!({
            "tick": tick,
            "run": report.run,
            "served": report.served,
            "coarse": report.coarse,
            "edges": mesh.coarse_edges_worked() - edges,
            "waiting": report.waiting,
            "visited": report.visited,
        }));
        let all = (0..starts.len()).all(|i| mesh.route(id(i)).is_some_and(|r| r.outcome.is_some()));
        if until.is_none() && report.waiting == 0 && all {
            until = Some(tick);
        }
        if until.is_some() {
            quiet += 1;
        }
    }
    serde_json::json!({
        "phase": name,
        "ticks_until_all": until,
        "per_tick": per_tick,
        "serving_ticks": serving.len(),
        "pass_ms_serving_median": median(serving.clone()),
        "pass_ms_serving_max": serving.iter().copied().fold(0.0, f64::max),
        "pass_ms_idle_median": median(idle),
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/navigation").to_owned()
    });
    let valley = ValleyCrop::read(std::path::Path::new(&folder))?.selection()?;
    let base = NavMesh::build_whole(valley.level(false), walker(), &mut TileBuilder::default());
    let points = points(&valley, &base);
    let routes = routes(&points);
    let starts: Vec<Vector3> = routes.iter().map(|r| r.1).collect();
    let count = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut rows = Vec::new();
    for allowance in ALLOWANCES {
        let mut mesh =
            NavMesh::build_whole(valley.level(false), walker(), &mut TileBuilder::default());
        for (index, (_, _, first, _)) in routes.iter().enumerate() {
            mesh.set_route(id(index), RouteRequest::to(*first, Number::ONE));
        }
        let set = phase(&mut mesh, &starts, allowance, count, "set");
        for (index, (_, _, _, second)) in routes.iter().enumerate() {
            mesh.set_route_goal(id(index), *second);
        }
        let moved = phase(&mut mesh, &starts, allowance, count, "new_goal");
        rows.push(serde_json::json!({ "allowance": allowance, "phases": [set, moved] }));
    }
    let mut ranges = serde_json::Map::new();
    for (range, ..) in RANGES {
        let n = routes.iter().filter(|r| r.0 == range).count();
        ranges.insert(range.to_owned(), n.into());
    }
    let record = serde_json::json!({
        "routes": ROUTES,
        "ranges": ranges,
        "points": points.len(),
        "workers": count,
        "default_allowance": thrum_nav::DEFAULT_ROUTE_ALLOWANCE,
        "search_limit": thrum_nav::DEFAULT_SEARCH_LIMIT,
        "allowances": rows,
    });
    println!("{}", serde_json::to_string_pretty(&record)?);
    Ok(())
}
