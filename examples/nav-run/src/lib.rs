//! Cross-target conformance for navigation: tile digests, query answers,
//! changes and a carried walker on the levels of `thrum-nav`'s own tests,
//! each result word in hexadecimal, and the reference trek's world digests.

use thrum_nav_fixtures::{levels, mover};

mod link_trek;
mod route_trek;
mod store;
mod trek;
pub use link_trek::link_trek;
pub use route_trek::route_trek;
#[cfg(target_os = "macos")]
pub use store::cook_trek;
#[cfg(not(target_arch = "wasm32"))]
pub use store::pack;
pub use store::{CookedTiles, StoreError};
pub use trek::{trek, trek_stored};

#[cfg(not(target_arch = "wasm32"))]
mod cells;
#[cfg(not(target_arch = "wasm32"))]
pub use cells::cells;

use std::fmt::Write;

use thrum_core::profile::Number;
use thrum_nav::{NavAgent, NavLevel, NavMesh, NavPath, NextCorner, PathOutcome, TileBuilder};
use thrum_sim3d::{FixedLevel, Vector3};

use levels::{
    agents, gate_box, gate_ground, mesh_of, named_ground, query_ground, query_points, ratio, vi,
    walker,
};

/// The SDK's example nav agent.
pub fn example_agent() -> NavAgent {
    walker()
}

/// The example nav agent with half its radius.
pub fn small_agent() -> NavAgent {
    levels::small()
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

fn number(out: &mut String, value: Number) {
    write!(out, " {:08x}", value.to_bits()).expect("writing to a String");
}

fn vector(out: &mut String, value: Vector3) {
    for component in [value.x, value.y, value.z] {
        number(out, component);
    }
}

fn whole(out: &mut String, value: impl Into<i64>) {
    write!(out, " {:x}", value.into()).expect("writing to a String");
}

fn tiles(out: &mut String, family: &str, mesh: &NavMesh) {
    for tile in mesh.tiles() {
        let [x, z] = tile.coord;
        write!(out, "{family}/{x}_{z} {:016x}", tile.digest()).expect("writing to a String");
        whole(out, i64::try_from(tile.to_bytes().len()).unwrap_or(-1));
        out.push('\n');
    }
}

fn outcome(value: PathOutcome) -> &'static str {
    match value {
        PathOutcome::Complete => "complete",
        PathOutcome::Incomplete => "incomplete",
        PathOutcome::NoWay => "noway",
    }
}

fn path_words(out: &mut String, path: Option<&NavPath>) {
    let Some(path) = path else {
        out.push_str(" none");
        return;
    };
    write!(out, " {}", outcome(path.outcome)).expect("writing to a String");
    whole(out, i64::try_from(path.visited).unwrap_or(-1));
    whole(out, i64::try_from(path.corridor.len()).unwrap_or(-1));
    for corner in &path.corners {
        vector(out, *corner);
    }
}

fn whole_mesh(level: &FixedLevel, agent: NavAgent) -> NavMesh {
    NavMesh::build_whole(NavLevel::new(level), agent, &mut TileBuilder::default())
}

/// Tiles of every level, for both nav agents.
fn tile_family(out: &mut String) {
    for (name, agent) in agents() {
        let mut builder = TileBuilder::default();
        for case in named_ground(&agent) {
            let mesh = mesh_of(&case, agent, &mut builder);
            tiles(out, &format!("tile/{name}/named-{}", case.name), &mesh);
        }
        for (level_name, level) in [
            ("trek", levels::trek()),
            ("query", query_ground()),
            ("gate-open", gate_ground(false, false)),
            ("gate-middle", gate_ground(true, false)),
            ("gate-edge", gate_ground(false, true)),
        ] {
            tiles(
                out,
                &format!("tile/{name}/{level_name}"),
                &whole_mesh(&level, agent),
            );
        }
    }
}

/// Every query on the query level, for both nav agents.
fn query_family(out: &mut String) {
    let points = query_points();
    let level = query_ground();
    for (name, agent) in agents() {
        let mesh = whole_mesh(&level, agent);
        let family = format!("query/{name}");
        let mut probes: Vec<(String, Vector3)> = points
            .iter()
            .map(|(p, at)| ((*p).to_owned(), *at))
            .collect();
        for x in (0..44).step_by(4) {
            for z in (-2..26).step_by(4) {
                probes.push((format!("grid-{x}-{z}"), vi(x, 0, z)));
            }
        }
        for (probe, at) in &probes {
            write!(out, "{family}/nearest/{probe}").expect("writing to a String");
            match mesh.nearest_point(*at) {
                Some(point) => {
                    let [x, z] = point.poly.tile;
                    write!(out, " {x} {z}").expect("writing to a String");
                    whole(out, point.poly.poly);
                    vector(out, point.at);
                    whole(out, point.area);
                    whole(out, point.gate.map_or(-1, i64::from));
                }
                None => out.push_str(" none"),
            }
            out.push('\n');
        }
        for (a_name, a) in &points {
            for (b_name, b) in &points {
                let path = mesh.path(*a, *b, 100_000);
                write!(out, "{family}/path/{a_name}/{b_name}").expect("writing to a String");
                path_words(out, path.as_ref());
                write!(
                    out,
                    " {} {}",
                    u8::from(mesh.reachable(*a, *b)),
                    u8::from(mesh.straight_walk(*a, *b))
                )
                .expect("writing to a String");
                out.push('\n');
            }
        }
        let (west, east) = (points[0].1, points[2].1);
        for limit in [1, 2, 4, 8, 16] {
            write!(out, "{family}/limited/{limit}").expect("writing to a String");
            path_words(out, mesh.path(west, east, limit).as_ref());
            out.push('\n');
        }
        if let Some(path) = mesh.path(west, points[3].1, 100_000) {
            write!(out, "{family}/length").expect("writing to a String");
            number(out, path.length());
            out.push('\n');
            for (index, pair) in path.corners.windows(2).enumerate() {
                for (place, at) in [("at", pair[0]), ("half", (pair[0] + pair[1]) / ratio(2, 1))] {
                    write!(out, "{family}/next/{index}-{place}").expect("writing to a String");
                    match mesh.next_corner(&path, at, ratio(1, 8)) {
                        Ok(NextCorner::Corner { at, last }) => {
                            vector(out, at);
                            whole(out, u8::from(last));
                        }
                        Ok(NextCorner::Link {
                            link,
                            kind,
                            far,
                            last,
                            ..
                        }) => {
                            out.push_str(" link");
                            whole(out, link);
                            whole(out, kind);
                            vector(out, far);
                            whole(out, u8::from(last));
                        }
                        Ok(NextCorner::Arrived) => out.push_str(" arrived"),
                        Err(_) => out.push_str(" stale"),
                    }
                    out.push('\n');
                }
            }
        }
        let mut edges = Vec::new();
        for (probe, at) in &probes[..points.len()] {
            mesh.boundary_edges(*at, ratio(3, 1), &mut edges);
            write!(out, "{family}/boundary/{probe}").expect("writing to a String");
            whole(out, i64::try_from(edges.len()).unwrap_or(-1));
            for [a, b] in &edges {
                vector(out, *a);
                vector(out, *b);
            }
            out.push('\n');
        }
    }
}

/// A gate closing and opening, in the middle of a tile and near its edge.
fn change_family(out: &mut String) {
    let (west, east) = (vi(4, 0, 6), vi(28, 0, 6));
    for (which, name) in [(0, "middle"), (1, "edge")] {
        let open = gate_ground(false, false);
        let closed = gate_ground(which == 0, which == 1);
        let mut mesh = whole_mesh(&open, walker());
        let held = mesh.path(west, east, 100_000);
        let (min, max) = gate_box(which);
        let family = format!("change/{name}");
        write!(out, "{family}/closed").expect("writing to a String");
        for coord in mesh.level_changed(min, max) {
            write!(out, " {} {}", coord[0], coord[1]).expect("writing to a String");
            whole(out, mesh.generation(coord).unwrap_or(u32::MAX));
        }
        out.push('\n');
        write!(out, "{family}/held").expect("writing to a String");
        let stale = held
            .as_ref()
            .is_some_and(|p| mesh.next_corner(p, p.corners[0], Number::ZERO).is_err());
        whole(out, u8::from(stale));
        out.push('\n');
        write!(out, "{family}/waiting").expect("writing to a String");
        path_words(out, mesh.path(west, east, 100_000).as_ref());
        out.push('\n');
        mesh.build_pending(NavLevel::new(&closed), &mut TileBuilder::default());
        tiles(out, &format!("{family}/rebuilt"), &mesh);
        write!(out, "{family}/round").expect("writing to a String");
        path_words(out, mesh.path(west, east, 100_000).as_ref());
        out.push('\n');
        mesh.level_changed(min, max);
        mesh.build_pending(NavLevel::new(&open), &mut TileBuilder::default());
        write!(out, "{family}/opened").expect("writing to a String");
        path_words(out, mesh.path(west, east, 100_000).as_ref());
        out.push('\n');
    }
}

/// A walker carried along the trek's path, for both nav agents.
fn walk_family(out: &mut String) {
    let level = levels::trek();
    let start = vi(2, 0, 2);
    let goal = levels::v(ratio(57, 2), ratio(1, 5), ratio(57, 2));
    for (name, agent) in agents() {
        let mesh = whole_mesh(&level, agent);
        let path = mesh.path(start, goal, 100_000);
        write!(out, "walk/{name}/path").expect("writing to a String");
        path_words(out, path.as_ref());
        out.push('\n');
        if let Some(path) = path {
            let carried = mover::carry(&level, &agent, &path);
            write!(out, "walk/{name}/carried {}", u8::from(carried.arrived))
                .expect("writing to a String");
            whole(out, i64::try_from(carried.ticks).unwrap_or(-1));
            vector(out, carried.end);
            out.push('\n');
        }
    }
}

/// Every vector: tile, query, change and walk families, in that order.
pub fn vector_rows() -> String {
    let mut out = String::new();
    tile_family(&mut out);
    query_family(&mut out);
    change_family(&mut out);
    walk_family(&mut out);
    out
}

/// Execute the vectors inside the browser and return the browser driver's JSON packet.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn vectors() -> String {
    serde_json::to_string(&vector_rows()).expect("a string encodes to JSON")
}

/// The tiles of the trek for one nav agent, built on `workers` threads that
/// each take every `workers`th tile of a shuffled order, joined by tile.
///
/// # Panics
/// Panics if a worker thread panics.
#[cfg(not(target_arch = "wasm32"))]
pub fn threaded_tiles(agent: NavAgent, workers: usize, seed: u64) -> Vec<([i32; 2], Vec<u8>)> {
    let level = levels::trek();
    let nav = NavLevel::new(&level);
    let mut order = thrum_nav::level_tiles(nav, &agent);
    let mut state = seed;
    for i in (1..order.len()).rev() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(state >> 33).unwrap_or(0) % (i + 1);
        order.swap(i, j);
    }
    let mut out: Vec<([i32; 2], Vec<u8>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                let order = &order;
                scope.spawn(move || {
                    let mut builder = TileBuilder::default();
                    order
                        .iter()
                        .skip(worker)
                        .step_by(workers)
                        .map(|&coord| (coord, builder.build(nav, &agent, coord).to_bytes()))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("a tile worker finishes"))
            .collect()
    });
    out.sort_by_key(|(coord, _)| *coord);
    out
}
