//! WP4.10: nav links added and removed by a rule while the level runs —
//! deterministic across four runs, changes no tile's bytes or generation,
//! stale on removal, encoded in nav state, and listed by overlay geometry.

use thrum_core::profile::{StateBytes, StateDecode, StateEncode, StateReader};
use thrum_nav::{
    Demand, Interest, MemoryStore, NavLevel, NavLink, NavMesh, NavState, NoStore, OverlayLinkState,
    PathOutcome, Stale, TileBuilder, TileStore, level_tiles,
};
use thrum_nav_fixtures::levels::{n, ratio, solid, vi, walker};
use thrum_sim3d::{FixedLevel, PieceBuilder};

use crate::support::executor;

const KIND_BRIDGE: u32 = 7;

fn encode(state: &NavState) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(|d| state.encode(d));
    bytes.into_bytes().expect("encode")
}

fn decode(bytes: &[u8]) -> NavState {
    let mut reader = StateReader::new(bytes, 1 << 20).expect("reader");
    NavState::decode(&mut reader).expect("decode")
}

fn islands() -> FixedLevel {
    let mut b = PieceBuilder::default();
    let pieces = vec![
        solid(&mut b, vi(0, -1, 0), vi(8, 0, 16)),
        solid(&mut b, vi(14, -1, 0), vi(24, 0, 16)),
    ];
    FixedLevel::assemble(&pieces)
}

#[test]
fn rule_added_link_changes_no_tile_is_in_nav_state_and_overlay_and_stale_when_removed() {
    let fixed = islands();
    let level = NavLevel::new(&fixed);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    let west = vi(3, 0, 8);
    let east = vi(20, 0, 8);
    assert!(!mesh.reachable(west, east));

    // Record every tile's bytes and generation before adding the link.
    let tiles_before: Vec<([i32; 2], u32, Vec<u8>)> = mesh
        .tiles()
        .map(|t| (t.coord, mesh.generation(t.coord).unwrap(), t.to_bytes()))
        .collect();
    let state_before = encode(mesh.state());

    // Add link while running.
    let bridge = NavLink::two_way(42, vi(6, 0, 8), vi(16, 0, 8), KIND_BRIDGE);
    assert!(mesh.add_link(bridge));

    // Tiles' bytes and generations are unchanged.
    let tiles_after: Vec<([i32; 2], u32, Vec<u8>)> = mesh
        .tiles()
        .map(|t| (t.coord, mesh.generation(t.coord).unwrap(), t.to_bytes()))
        .collect();
    assert_eq!(tiles_before, tiles_after);

    // Nav state differs and decoding before-state has no such link.
    let state_after = encode(mesh.state());
    assert_ne!(state_before, state_after);
    assert!(decode(&state_before).link(42).is_none());
    assert!(decode(&state_after).link(42).is_some());

    // Path takes the added link; overlay lists it as usable.
    let path = mesh.path(west, east, 10_000).expect("bridge path");
    assert_eq!(path.outcome, PathOutcome::Complete);
    assert_eq!(path.links.len(), 1);
    assert_eq!(path.links[0].link, 42);
    assert_eq!(path.links[0].kind, KIND_BRIDGE);
    let geom = mesh.overlay([0, 0], [3, 2], Some(&path));
    assert_eq!(geom.links.len(), 1);
    assert_eq!(geom.links[0].id, 42);
    assert_eq!(geom.links[0].state, OverlayLinkState::Usable);

    // Removing the link makes held path stale and no new path takes it.
    assert!(mesh.remove_link(42));
    assert_eq!(mesh.next_corner(&path, west, ratio(1, 4)), Err(Stale));
    let after_remove = mesh.path(west, east, 10_000).expect("no way");
    assert_eq!(after_remove.outcome, PathOutcome::NoWay);
    assert_eq!(after_remove.links.len(), 0);
    assert_eq!(mesh.overlay([0, 0], [3, 2], None).links.len(), 0);
}

#[test]
fn rule_added_link_becomes_usable_on_same_tick_in_four_runs() {
    let fixed = islands();
    let level = NavLevel::new(&fixed);
    let agent = walker();

    let mut full_store = MemoryStore::default();
    let mut builder = TileBuilder::default();
    let mut price_mesh = NavMesh::new(agent);
    for coord in level_tiles(level, &agent) {
        let p = price_mesh.price(level, coord);
        let tile = builder.build(level, &agent, coord);
        full_store.put(p.identity, tile.to_stored(p.identity));
    }

    let run = |many: bool, use_store: bool| -> Option<i32> {
        let exec = executor(many);
        let store: &dyn TileStore = if use_store { &full_store } else { &NoStore };
        let mut mesh = NavMesh::new(agent);
        let demand = Demand {
            allowance: 40_000,
            margin: n(64),
        };
        let west = vi(3, 0, 8);
        let east = vi(20, 0, 8);
        for tick in 0..80i32 {
            if tick == 3 {
                assert!(mesh.add_link(NavLink::two_way(
                    42,
                    vi(6, 0, 8),
                    vi(16, 0, 8),
                    KIND_BRIDGE
                )));
            }
            let interests = [Interest {
                at: west,
                radius: n(4 + tick),
            }];
            mesh.step_with_store(level, &interests, demand, store);
            mesh.ready(level, store, |jobs, build| {
                exec.for_each_mut(jobs, build);
            });
            if let Some(p) = mesh.path(west, east, 10_000)
                && p.outcome == PathOutcome::Complete
                && !p.links.is_empty()
            {
                return Some(tick);
            }
        }
        None
    };

    let t1 = run(false, false);
    let t2 = run(true, false);
    let t3 = run(false, true);
    let t4 = run(true, true);
    assert!(t1.is_some());
    assert_eq!(t1, t2);
    assert_eq!(t1, t3);
    assert_eq!(t1, t4);
}
