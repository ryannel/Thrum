//! WP4.2: nav link state (closing, opening, staleness, nav state encode/decode,
//! tiles on demand across four runs, gate invalidation under a link end, and
//! unattached links).

use thrum_core::profile::{StateBytes, StateDecode, StateEncode, StateReader};
use thrum_nav::{
    Demand, Interest, MemoryStore, NavLevel, NavLink, NavMesh, NavState, NoStore, PathOutcome,
    Stale, TileBuilder, TileStore, level_tiles,
};
use thrum_nav_fixtures::levels::{n, ratio, solid, vi, walker};
use thrum_sim3d::{FixedLevel, PieceBuilder};

use crate::support::executor;

const KIND_JUMP: u32 = 1;

fn encode(state: &NavState) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(|d| state.encode(d));
    bytes.into_bytes().expect("encode nav state")
}

fn decode(bytes: &[u8]) -> NavState {
    let mut reader = StateReader::new(bytes, 1 << 20).expect("reader");
    NavState::decode(&mut reader).expect("decode nav state")
}

fn chasm_level(gate_closed: bool) -> (FixedLevel, Vec<NavLink>) {
    let mut b = PieceBuilder::default();
    let mut pieces = vec![
        // West island: x in 0..8, z in 0..16
        solid(&mut b, vi(0, -1, 0), vi(8, 0, 16)),
        // East island: x in 14..24, z in 0..16 (chasm x in 8..14)
        solid(&mut b, vi(14, -1, 0), vi(24, 0, 16)),
    ];
    if gate_closed {
        // A solid obstacle over the east link end.
        pieces.push(solid(&mut b, vi(14, 0, 6), vi(18, 3, 10)));
    }
    let fixed = FixedLevel::assemble(&pieces);
    let links = vec![NavLink::two_way(1, vi(6, 0, 8), vi(16, 0, 8), KIND_JUMP)];
    (fixed, links)
}

#[test]
fn closing_and_opening_a_link_marks_paths_stale_and_lives_in_nav_state() {
    let (fixed, links) = chasm_level(false);
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    let west = vi(3, 0, 8);
    let east = vi(20, 0, 8);
    let path = mesh.path(west, east, 10_000).expect("open path");
    assert_eq!(path.outcome, PathOutcome::Complete);
    assert_eq!(path.links.len(), 1);
    assert!(mesh.next_corner(&path, west, ratio(1, 4)).is_ok());

    let before_bytes = encode(mesh.state());
    let before_gen = mesh.state().link(1).expect("link").generation;
    assert!(mesh.state().link(1).expect("link").open);

    // Close the link.
    assert!(mesh.set_link_open(1, false));
    let closed_bytes = encode(mesh.state());
    assert_ne!(before_bytes, closed_bytes);
    assert!(!mesh.state().link(1).expect("link").open);
    assert_ne!(mesh.state().link(1).expect("link").generation, before_gen);

    // Held path reports stale, and no new path crosses it.
    assert_eq!(mesh.next_corner(&path, west, ratio(1, 4)), Err(Stale));
    let blocked = mesh.path(west, east, 10_000).expect("blocked path");
    assert_eq!(blocked.outcome, PathOutcome::NoWay);
    assert_eq!(blocked.links.len(), 0);

    // Decoding the state from before the close restores open and earlier generation.
    let restored = decode(&before_bytes);
    let restored_link = restored.link(1).expect("restored link");
    assert!(restored_link.open);
    assert_eq!(restored_link.generation, before_gen);

    // Reopening brings the way back.
    assert!(mesh.set_link_open(1, true));
    let reopened = mesh.path(west, east, 10_000).expect("reopened path");
    assert_eq!(reopened.outcome, PathOutcome::Complete);
    assert_eq!(reopened.links.len(), 1);
    // Old path from before the close is still stale (generation rose).
    assert_eq!(mesh.next_corner(&path, west, ratio(1, 4)), Err(Stale));
}

#[test]
fn link_becomes_usable_on_same_tick_across_four_runs_and_waits_for_tiles() {
    let (fixed, links) = chasm_level(false);
    let level = NavLevel::new(&fixed).with_links(&links);
    let agent = walker();

    // Pre-populate a full memory store.
    let mut full_store = MemoryStore::default();
    let mut builder = TileBuilder::default();
    let mut price_mesh = NavMesh::new(agent);
    for coord in level_tiles(level, &agent) {
        let p = price_mesh.price(level, coord);
        let tile = builder.build(level, &agent, coord);
        full_store.put(p.identity, tile.to_stored(p.identity));
    }

    let run = |many: bool, use_store: bool| -> (Option<i32>, bool) {
        let exec = executor(many);
        let store: &dyn TileStore = if use_store { &full_store } else { &NoStore };
        let mut mesh = NavMesh::new(agent);
        let demand = Demand {
            allowance: 40_000,
            margin: n(64),
        };
        let west = vi(3, 0, 8);
        let east = vi(20, 0, 8);
        let mut saw_incomplete = false;
        let mut usable_tick = None;
        for tick in 0..80i32 {
            let interests = [Interest {
                at: west,
                radius: n(4 + tick),
            }];
            mesh.step_with_store(level, &interests, demand, store);
            mesh.ready(level, store, |jobs, build| {
                exec.for_each_mut(jobs, build);
            });
            if let Some(p) = mesh.path(west, east, 10_000) {
                if p.outcome == PathOutcome::Incomplete && p.links.is_empty() {
                    saw_incomplete = true;
                }
                if p.outcome == PathOutcome::Complete
                    && !p.links.is_empty()
                    && usable_tick.is_none()
                {
                    usable_tick = Some(tick);
                    break;
                }
            }
        }
        (usable_tick, saw_incomplete)
    };

    let (t1, inc1) = run(false, false);
    let (t2, inc2) = run(true, false);
    let (t3, inc3) = run(false, true);
    let (t4, inc4) = run(true, true);

    assert!(t1.is_some(), "link eventually becomes usable");
    assert!(
        inc1 && inc2 && inc3 && inc4,
        "incomplete while far tile waits"
    );
    assert_eq!(t1, t2);
    assert_eq!(t1, t3);
    assert_eq!(t1, t4);
}

#[test]
fn gate_change_under_link_end_disables_link_until_rebuilt_and_unattached_link_is_never_taken() {
    let (fixed, links) = chasm_level(false);
    let level = NavLevel::new(&fixed).with_links(&links);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());

    let west = vi(3, 0, 8);
    let east = vi(20, 0, 8);
    assert_eq!(
        mesh.path(west, east, 10_000).expect("before").outcome,
        PathOutcome::Complete
    );

    // A piece change under the east link end leaves its tile waiting.
    let changed = mesh.level_changed(vi(15, 0, 7), vi(17, 2, 9));
    assert_ne!(changed.len(), 0);
    let waiting = mesh.path(west, east, 10_000).expect("while waiting");
    assert_eq!(waiting.links.len(), 0);
    assert_ne!(waiting.outcome, PathOutcome::Complete);

    // Rebuilding restores the link.
    mesh.build_pending(level, &mut TileBuilder::default());
    let restored = mesh.path(west, east, 10_000).expect("after rebuild");
    assert_eq!(restored.outcome, PathOutcome::Complete);
    assert_eq!(restored.links.len(), 1);

    // A link with an end over the chasm (no nearest point) is never taken.
    let bad_links = [NavLink::two_way(
        99,
        vi(6, 0, 8),
        vi(11, 0, 8), // chasm centre, > height (1.8) from both banks (x=8 and x=14)
        KIND_JUMP,
    )];
    let bad_mesh = NavMesh::build_whole(
        NavLevel::new(&fixed).with_links(&bad_links),
        walker(),
        &mut TileBuilder::default(),
    );
    let p = bad_mesh.path(west, east, 10_000).expect("path");
    assert_eq!(p.links.len(), 0);
    assert_eq!(p.outcome, PathOutcome::NoWay);
}
