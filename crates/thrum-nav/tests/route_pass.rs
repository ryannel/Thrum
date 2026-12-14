//! WP7.2: the route pass serves many routes round robin under a per-tick
//! allowance, gives the same answers however it is run, keeps a stale
//! waiting route on the good part of its path, and keeps route state in the
//! nav state.

use std::collections::BTreeMap;

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_nav::{
    Demand, Interest, MemoryStore, NavLevel, NavMesh, NavState, Next, NoStore, RouteRequest,
    RouteSearch, RouteView, TileBuilder, TileStore,
};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio, walker},
    mover::step_toward,
    routes::{route_block, route_goal, route_ground, route_ground_blocked, route_start},
};

const ROUTES: u64 = 64;
/// Polygons visited per tick: a few searches.
const SMALL: u64 = 120;
const TICKS: usize = 120;

fn id(k: u64) -> StableId {
    StableId(u128::from(100 + k))
}

/// Starts west of the wall, goals east of it, spread so searches differ.
pub(super) fn ends(k: u64) -> (Vector3, Vector3) {
    let k = i32::try_from(k).expect("few routes");
    let start = Vector3::new(
        n(2 + (k % 8) * 2),
        Number::ZERO,
        n(2 + (k / 8) * 3) + ratio(1, 2),
    );
    let goal = Vector3::new(n(28 + (k % 4) * 4), Number::ZERO, n(2 + (k % 16)));
    (start, goal)
}

fn serial(jobs: &mut [RouteSearch], run: &(dyn Fn(&mut RouteSearch) + Sync)) {
    jobs.iter_mut().for_each(run);
}

/// Searches run on every worker of the registered runtime's executor.
fn workers(jobs: &mut [RouteSearch], run: &(dyn Fn(&mut RouteSearch) + Sync)) {
    crate::support::executor(true).for_each_mut(jobs, run);
}

fn interest() -> Interest {
    Interest {
        at: Vector3::new(n(24), Number::ZERO, n(16)),
        radius: n(100),
    }
}

fn demand() -> Demand {
    Demand {
        allowance: 100_000,
        margin: n(100),
    }
}

/// A mesh whose tiles come on demand from the store, ticked until every tile
/// of the level is usable.
fn on_demand(level: &FixedLevel, store: &dyn TileStore) -> NavMesh {
    let nav = NavLevel::new(level);
    let mut mesh = NavMesh::new(walker());
    let whole = thrum_nav::level_tiles(nav, mesh.agent());
    let all = |mesh: &NavMesh| whole.iter().all(|&coord| mesh.tile(coord).is_some());
    for _ in 0..64 {
        mesh.step(nav, &[interest()], demand());
        mesh.ready(nav, store, |jobs, build| jobs.iter_mut().for_each(build));
        if mesh.state().queue().is_empty() && all(&mesh) {
            break;
        }
    }
    assert!(all(&mesh), "the level's tiles never all came");
    mesh
}

fn full_store(level: &FixedLevel) -> MemoryStore {
    let nav = NavLevel::new(level);
    let mut mesh = NavMesh::build_whole(nav, walker(), &mut TileBuilder::default());
    let mut store = MemoryStore::default();
    let coords: Vec<[i32; 2]> = mesh.tiles().map(|t| t.coord).collect();
    for coord in coords {
        let identity = mesh.price(nav, coord).identity;
        let bytes = mesh.tile(coord).expect("usable").to_stored(identity);
        store.put(identity, bytes);
    }
    store
}

type Tick = ((usize, usize, usize), Vec<(StableId, Next)>);

/// Each tick's counts and each route's step, with 64 routes set on tick 0
/// and their walkers standing at their starts.
fn run(store: &dyn TileStore, threads: bool) -> (Vec<Tick>, Vec<Vec<StableId>>) {
    let level = route_ground();
    let mut mesh = on_demand(&level, store);
    for k in 0..ROUTES {
        mesh.set_route(id(k), RouteRequest::to(ends(k).1, ratio(1, 4)));
    }
    let starts: BTreeMap<StableId, Vector3> = (0..ROUTES).map(|k| (id(k), ends(k).0)).collect();
    let mut ticks = Vec::new();
    let mut served_by_tick = Vec::new();
    for _ in 0..TICKS {
        let before: BTreeMap<StableId, Option<_>> = starts
            .keys()
            .map(|&id| (id, mesh.route(id).and_then(|r| r.outcome)))
            .collect();
        let place = |id: StableId| starts.get(&id).copied();
        let report = if threads {
            mesh.route_pass(&place, SMALL, workers)
        } else {
            mesh.route_pass(&place, SMALL, serial)
        };
        let served: Vec<StableId> = starts
            .keys()
            .filter(|&&id| {
                before[&id].is_none() && mesh.route(id).and_then(|r| r.outcome).is_some()
            })
            .copied()
            .collect();
        assert_eq!(served.len(), report.served);
        served_by_tick.push(served);
        let steps = starts
            .keys()
            .map(|&id| (id, mesh.next_step(id).expect("a route")))
            .collect();
        ticks.push(((report.served, report.waiting, report.visited), steps));
    }
    (ticks, served_by_tick)
}

#[test]
fn sixty_four_routes_are_served_round_robin_and_every_run_agrees() {
    let level = route_ground();
    let store = full_store(&level);
    let (one, served) = run(&NoStore, false);
    // A few searches a tick, in entity order, each tick after the last served.
    let mut order = Vec::new();
    let mut busy = 0;
    for (tick, ids) in served.iter().enumerate() {
        if ids.is_empty() {
            continue;
        }
        busy += 1;
        assert!(ids.len() < 16, "tick {tick} served {}", ids.len());
        order.extend(ids.iter().copied());
    }
    let expected: Vec<StableId> = (0..ROUTES).map(id).collect();
    assert_eq!(order, expected, "not served in entity order once each");
    assert!(busy > 4, "served over only {busy} ticks");
    let (last_counts, last_steps) = one.last().expect("ticks");
    assert_eq!(last_counts.1, 0, "routes left waiting");
    assert!(
        last_steps
            .iter()
            .all(|(_, next)| matches!(next, Next::Corner { .. })),
        "a route without its path: {last_steps:?}"
    );
    let (many, _) = run(&NoStore, true);
    let (stored, _) = run(&store, false);
    let (stored_many, _) = run(&store, true);
    for (name, other) in [
        ("many workers", &many),
        ("full store", &stored),
        ("both", &stored_many),
    ] {
        for (tick, (a, b)) in one.iter().zip(other.iter()).enumerate() {
            assert_eq!(a, b, "{name}: tick {tick}");
        }
    }
}

#[test]
fn a_stale_route_waiting_its_turn_keeps_its_corners_up_to_the_changed_tile() {
    let mut level = route_ground();
    let mut mesh =
        NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
    let me = StableId(1);
    mesh.set_route(me, RouteRequest::to(route_goal(), ratio(1, 4)));
    let agent = walker();
    let mut foot = route_start();
    for _ in 0..30 {
        mesh.route_pass(&|_| Some(foot), 100_000, serial);
        if let Some(Next::Corner { at, .. }) = mesh.next_step(me) {
            foot = step_toward(&level, &agent, agent.layers, foot, at, n(1) / n(5));
        }
    }
    let held = mesh.route(me).expect("a route").corners_left;
    assert!(held.iter().any(|c| c.x > n(32)), "{held:?}");
    level = route_ground_blocked();
    let (min, max) = route_block();
    let changed = mesh.piece_changed(NavLevel::new(&level), min, max);
    assert_ne!(changed, Vec::<[i32; 2]>::new());
    let nav = NavLevel::new(&level);
    let mut waited = 0;
    for tick in 0..20 {
        mesh.step(nav, &[interest()], demand());
        mesh.ready(nav, &NoStore, |jobs, build| jobs.iter_mut().for_each(build));
        // No allowance: once the changed tiles are back the route waits its
        // turn every tick, and is never served.
        let report = mesh.route_pass(&|_| Some(foot), 0, serial);
        assert_eq!(report.served, 0, "tick {tick}");
        waited += report.waiting;
        let view = mesh.route(me).expect("a route");
        assert!(
            matches!(view.next, Next::Corner { .. }),
            "tick {tick}: {:?}",
            view.next
        );
        assert_ne!(view.corners_left, Vec::<Vector3>::new());
        assert!(
            view.corners_left.iter().all(|c| c.x <= n(32)),
            "tick {tick}: a corner past the changed tile {:?}",
            view.corners_left
        );
        // Those corners are the ones the held path had before the change.
        for corner in &view.corners_left {
            assert!(
                held.contains(corner) || corner.x == n(32) || corner.z == n(8) || corner.z == n(16),
                "tick {tick}: {corner:?} not on the held path {held:?}"
            );
        }
    }
    assert!(waited > 0, "the route never waited for its turn");
}

fn encoded(state: &NavState) -> Vec<u8> {
    let mut bytes = StateBytes::new(1 << 22);
    bytes.record(|digest: &mut Digest<'_>| state.encode(digest));
    bytes.into_bytes().expect("the state fits")
}

fn decoded(bytes: &[u8]) -> NavState {
    let mut reader = StateReader::new(bytes, 1 << 22).expect("a reader");
    NavState::decode(&mut reader).expect("the state decodes")
}

#[test]
fn route_state_is_in_the_nav_state_and_comes_back_from_an_earlier_tick() {
    let level = route_ground();
    let mut mesh =
        NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
    let cleared = encoded(mesh.state());
    for k in 0..8 {
        mesh.set_route(id(k), RouteRequest::to(ends(k).1, ratio(1, 4)));
    }
    let set = encoded(mesh.state());
    assert_ne!(set, cleared, "a route set left no mark in the nav state");
    let agent = walker();
    let mut feet: BTreeMap<StableId, Vector3> = (0..8).map(|k| (id(k), ends(k).0)).collect();
    let mut kept: Vec<(Vec<u8>, Vec<RouteView>)> = Vec::new();
    for _ in 0..40 {
        let place = |id: StableId| feet.get(&id).copied();
        mesh.route_pass(&place, 60, serial);
        let views: Vec<RouteView> = feet
            .keys()
            .map(|&id| mesh.route(id).expect("a route"))
            .collect();
        kept.push((encoded(mesh.state()), views));
        for (id, foot) in &mut feet {
            if let Some(Next::Corner { at, .. }) = mesh.next_step(*id) {
                *foot = step_toward(&level, &agent, agent.layers, *foot, at, n(1) / n(5));
            }
        }
    }
    for (tick, (bytes, views)) in kept.iter().enumerate().step_by(7) {
        let mut back =
            NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
        back.restore(&decoded(bytes));
        // A rewind readies the tiles its state names before anything reads them.
        back.ready(NavLevel::new(&level), &NoStore, |jobs, build| {
            jobs.iter_mut().for_each(build);
        });
        let again: Vec<RouteView> = feet
            .keys()
            .map(|&id| back.route(id).expect("a route"))
            .collect();
        assert_eq!(&again, views, "tick {tick}");
    }
    // The tick's views differ along the way, so the comparison means something.
    assert_ne!(kept[3].1, kept[30].1);
    for k in 0..8 {
        assert!(mesh.clear_route(id(k)));
    }
    assert_eq!(
        encoded(mesh.state()),
        cleared,
        "a cleared route left a mark"
    );
}
