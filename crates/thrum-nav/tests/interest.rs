//! WP2.3: tiles built on demand round a moving point of interest, paid for
//! from a credit in admitted cost, the same in every run whatever the store
//! and the worker count.

use std::collections::BTreeMap;

use thrum_core::profile::Number;
use thrum_nav::{
    BuildJob, Demand, Interest, MemoryStore, NavLevel, NavMesh, NoStore, TileBuilder, TileStatus,
    TileStore, level_tiles,
};
use thrum_nav_fixtures::levels::{n, query_ground, strip, v, walker};
use thrum_sim3d::FixedLevel;

const TICKS: i32 = 60;
const ALLOWANCE: u64 = 9_000;

fn demand() -> Demand {
    Demand {
        allowance: ALLOWANCE,
        margin: n(4),
    }
}

/// Where the point of interest stands on a tick: east along the strip and
/// back, so tiles behind it are dropped and rebuilt on its return.
fn interest(tick: i32) -> Interest {
    let leg = TICKS / 2;
    let x = if tick < leg {
        4 + 2 * tick
    } else {
        4 + 2 * (TICKS - tick)
    };
    Interest {
        at: v(n(x), Number::ZERO, n(12)),
        radius: n(10),
    }
}

#[derive(Debug, Default, PartialEq)]
struct Record {
    /// Per tile: admitted cost, tick it became usable, digest when usable.
    tiles: BTreeMap<([i32; 2], i32), (u64, i32, u64)>,
    /// Per tick: the nearest point and a path to the point of interest's goal.
    answers: Vec<String>,
}

fn serial(jobs: &mut [BuildJob], run: &(dyn Fn(&mut BuildJob) + Sync)) {
    jobs.iter_mut().for_each(run);
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test builds on threads to prove the results do not depend on them"
)]
fn threaded(jobs: &mut [BuildJob], run: &(dyn Fn(&mut BuildJob) + Sync)) {
    let chunk = jobs.len().div_ceil(4).max(1);
    std::thread::scope(|scope| {
        for part in jobs.chunks_mut(chunk) {
            scope.spawn(move || part.iter_mut().for_each(run));
        }
    });
}

struct Run<'a> {
    store: &'a dyn TileStore,
    workers: bool,
    empty_at: Option<i32>,
    keep: Option<&'a mut MemoryStore>,
}

fn run(fixed: &FixedLevel, mut options: Run<'_>) -> (Record, usize) {
    let level = NavLevel::new(fixed);
    let mut mesh = NavMesh::new(walker());
    let mut record = Record::default();
    let mut credit = 0u64;
    let mut built = 0;
    let mut admitted_at: BTreeMap<[i32; 2], u64> = BTreeMap::new();
    for tick in 0..TICKS {
        if options.empty_at == Some(tick) {
            mesh.empty_cache();
        }
        let report = mesh.step(level, &[interest(tick)], demand());
        let spent: u64 = report.admitted.iter().map(|(_, cost)| cost).sum();
        assert!(
            spent <= credit + ALLOWANCE,
            "tick {tick}: spent {spent} of {credit} + allowance"
        );
        if mesh.state().queue().is_empty() {
            assert_eq!(report.credit, 0, "an empty queue keeps no credit");
        } else {
            assert_eq!(report.credit, credit + ALLOWANCE - spent, "tick {tick}");
        }
        credit = report.credit;
        for (coord, cost) in &report.admitted {
            admitted_at.insert(*coord, *cost);
        }
        let counts = if options.workers {
            mesh.ready(level, options.store, threaded)
        } else {
            mesh.ready(level, options.store, serial)
        };
        built += counts.built;
        for coord in &report.usable {
            let tile = mesh.tile(*coord).expect("a usable tile has bytes").clone();
            let cost = admitted_at[coord];
            record
                .tiles
                .insert((*coord, tick), (cost, tick, tile.digest()));
            if let Some(store) = options.keep.as_deref_mut() {
                let identity = mesh.price(level, *coord).identity;
                store.put(identity, tile.to_bytes());
            }
        }
        let at = interest(tick).at;
        let goal = v(at.x + n(6), Number::ZERO, n(4));
        let near = mesh.nearest_point(at).map(|p| p.at);
        let path = mesh.path(at, goal, 10_000).map(|p| (p.outcome, p.corners));
        record.answers.push(format!("{tick} {near:?} {path:?}"));
    }
    if let Some(store) = options.keep.as_deref_mut() {
        // The tiles admitted on the last tick become usable on the next.
        mesh.step(level, &[interest(TICKS - 1)], demand());
        mesh.ready(level, &NoStore, serial);
        let coords: Vec<[i32; 2]> = mesh.tiles().map(|t| t.coord).collect();
        for coord in coords {
            let bytes = mesh.tile(coord).expect("usable").to_bytes();
            store.put(mesh.price(level, coord).identity, bytes);
        }
    }
    (record, built)
}

#[test]
fn every_run_admits_the_same_tiles_on_the_same_ticks_at_the_same_cost() {
    let fixed = strip();
    let mut warm = MemoryStore::default();
    let (cold, cold_built) = run(
        &fixed,
        Run {
            store: &NoStore,
            workers: false,
            empty_at: None,
            keep: Some(&mut warm),
        },
    );
    assert!(
        cold.tiles.len() >= 20,
        "{} tiles became usable",
        cold.tiles.len()
    );
    assert!(cold_built > 0);
    assert_ne!(warm.len(), 0);
    let (warmed, warm_built) = run(
        &fixed,
        Run {
            store: &warm,
            workers: false,
            empty_at: None,
            keep: None,
        },
    );
    assert_eq!(warmed, cold, "a warm store changes nothing");
    assert_eq!(warm_built, 0, "a warm store builds nothing");
    let (many, _) = run(
        &fixed,
        Run {
            store: &NoStore,
            workers: true,
            empty_at: None,
            keep: None,
        },
    );
    assert_eq!(many, cold, "many workers change nothing");
    let (warm_many, _) = run(
        &fixed,
        Run {
            store: &warm,
            workers: true,
            empty_at: None,
            keep: None,
        },
    );
    assert_eq!(warm_many, cold);
}

#[test]
fn emptying_the_tile_cache_between_two_ticks_changes_no_later_answer() {
    let fixed = strip();
    let options = |empty_at| Run {
        store: &NoStore,
        workers: false,
        empty_at,
        keep: None,
    };
    let (reference, built) = run(&fixed, options(None));
    for tick in [7, 23, 41] {
        let (emptied, rebuilt) = run(&fixed, options(Some(tick)));
        assert_eq!(emptied, reference, "cache emptied before tick {tick}");
        assert!(rebuilt > built, "the emptied cache was rebuilt");
    }
}

#[test]
fn a_tile_that_costs_more_than_an_allowance_waits_the_ticks_its_cost_takes() {
    let fixed = strip();
    let level = NavLevel::new(&fixed);
    let mut mesh = NavMesh::new(walker());
    // A radius of zero wants only the tile under the point.
    let point = Interest {
        at: v(n(12), Number::ZERO, n(12)),
        radius: Number::ZERO,
    };
    let coord = walker().tile_of(point.at.x, point.at.z);
    let cost = mesh.price(level, coord).cost;
    let allowance = cost / 3 + 1;
    assert!(cost > allowance);
    let ticks_to_pay = cost.div_ceil(allowance);
    let rule = Demand {
        allowance,
        margin: n(4),
    };
    let mut admitted = None;
    for tick in 1..=10u64 {
        let report = mesh.step(level, &[point], rule);
        let usable = mesh.state().slot(coord).map(|s| s.status) == Some(TileStatus::Usable);
        if let Some(at) = admitted {
            assert!(usable, "usable on the tick after the one that admitted it");
            assert_eq!(tick, at + 1);
            break;
        }
        assert!(!usable);
        if report.admitted.iter().any(|(c, _)| *c == coord) {
            assert_eq!(tick, ticks_to_pay, "admitted once the credit covers {cost}");
            admitted = Some(tick);
        }
        mesh.ready(level, &NoStore, serial);
    }
    assert!(admitted.is_some());
}

#[test]
fn a_dropped_tile_is_rebuilt_to_the_same_bytes_on_return() {
    let fixed = strip();
    let level = NavLevel::new(&fixed);
    let mut mesh = NavMesh::new(walker());
    let rule = Demand {
        allowance: u64::MAX / 4,
        margin: n(4),
    };
    let home = Interest {
        at: v(n(6), Number::ZERO, n(12)),
        radius: n(6),
    };
    let away = Interest {
        at: v(n(70), Number::ZERO, n(12)),
        radius: n(6),
    };
    let mut first = BTreeMap::new();
    for _ in 0..2 {
        mesh.step(level, &[home], rule);
        mesh.ready(level, &NoStore, serial);
    }
    for tile in mesh.tiles() {
        first.insert(tile.coord, (tile.digest(), mesh.generation(tile.coord)));
    }
    assert_ne!(first.len(), 0);
    let report = mesh.step(level, &[away], rule);
    for coord in first.keys() {
        assert!(
            report.dropped.contains(coord),
            "{coord:?} left by more than the margin"
        );
        assert!(mesh.tile(*coord).is_none());
    }
    mesh.ready(level, &NoStore, serial);
    // Emptying the cache makes the return a real rebuild.
    mesh.empty_cache();
    for _ in 0..2 {
        mesh.step(level, &[home], rule);
        mesh.ready(level, &NoStore, serial);
    }
    for (coord, (digest, generation)) in &first {
        let tile = mesh.tile(*coord).expect("rebuilt on return");
        assert_eq!(tile.digest(), *digest, "{coord:?} has the same bytes");
        assert!(
            mesh.generation(*coord) > *generation,
            "a returning tile has a new generation"
        );
    }
}

#[test]
fn a_tile_within_the_margin_is_kept() {
    let fixed = strip();
    let level = NavLevel::new(&fixed);
    let mut mesh = NavMesh::new(walker());
    let rule = Demand {
        allowance: u64::MAX / 4,
        margin: n(8),
    };
    let at = |x: i32| Interest {
        at: v(n(x), Number::ZERO, n(12)),
        radius: n(4),
    };
    mesh.step(level, &[at(4)], rule);
    mesh.ready(level, &NoStore, serial);
    let held: Vec<[i32; 2]> = mesh.state().slots().map(|(c, _)| c).collect();
    // Four units on, every held tile is within the radius plus the margin.
    let report = mesh.step(level, &[at(8)], rule);
    assert_eq!(report.dropped.len(), 0);
    for coord in held {
        assert!(mesh.state().slot(coord).is_some());
    }
}

#[test]
fn a_small_level_builds_every_tile_before_its_first_tick() {
    let fixed = query_ground();
    let level = NavLevel::new(&fixed);
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    let tiles = level_tiles(level, &walker());
    assert!(tiles.len() >= 6);
    assert_eq!(mesh.state().queue().len(), 0);
    for coord in tiles {
        assert_eq!(
            mesh.state().slot(coord).map(|s| s.status),
            Some(TileStatus::Usable)
        );
        assert!(mesh.tile(coord).is_some());
    }
    assert!(
        mesh.path(
            v(n(4), Number::ZERO, n(4)),
            v(n(30), Number::ZERO, n(4)),
            10_000
        )
        .is_some_and(|p| p.is_complete())
    );
}

#[test]
fn the_nav_state_round_trips_and_a_restore_readies_the_same_tiles() {
    use thrum_core::profile::{Digest, StateBytes, StateDecode, StateEncode, StateReader};
    let fixed = strip();
    let level = NavLevel::new(&fixed);
    let mut mesh = NavMesh::new(walker());
    let mut saved = None;
    let mut later = Vec::new();
    for tick in 0..30 {
        if tick == 10 {
            saved = Some(mesh.state().clone());
        }
        mesh.step(level, &[interest(tick)], demand());
        mesh.ready(level, &NoStore, serial);
        if tick >= 10 {
            later.push(
                mesh.tiles()
                    .map(thrum_nav::NavTile::digest)
                    .collect::<Vec<_>>(),
            );
        }
    }
    let saved = saved.expect("saved");
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(|digest: &mut Digest<'_>| saved.encode(digest));
    let bytes = bytes.into_bytes().expect("fits");
    let mut reader = StateReader::new(&bytes, 1 << 20).expect("a reader");
    let decoded = thrum_nav::NavState::decode(&mut reader).expect("decodes");
    assert_eq!(decoded, saved);
    mesh.restore(&decoded);
    for (index, tick) in (10..30).enumerate() {
        mesh.step(level, &[interest(tick)], demand());
        mesh.ready(level, &NoStore, serial);
        let digests: Vec<u64> = mesh.tiles().map(thrum_nav::NavTile::digest).collect();
        assert_eq!(digests, later[index], "tick {tick} after the restore");
    }
}
