//! WP7.13: a nav gate's lock, its state, its ground and its leaf follow
//! mechanism 13, on the gate rooms with a third doorway and its thin gate.

use std::collections::BTreeMap;

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_nav::{
    NavFilter, NavGate, NavLevel, NavMesh, NavState, Next, PathOutcome, RouteRequest, TileBuilder,
    TileId,
};
use thrum_sim3d::{FixedLevel, Piece, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio, walker},
    mover::step_toward,
    routes::{
        DOOR, LOCK, LOCKED, THIN, across, gate_room_pieces, gate_rooms, leaf_of, room_gates,
        small_leaf, thin_gate,
    },
};

const LIMIT: usize = 100_000;

fn all_gates() -> Vec<NavGate> {
    let mut gates = room_gates();
    gates.push(thin_gate());
    gates
}

fn mesh(level: &FixedLevel, gates: &[NavGate]) -> NavMesh {
    NavMesh::build_whole(
        NavLevel::new(level).with_gates(gates),
        walker(),
        &mut TileBuilder::default(),
    )
}

fn decoded(state: &NavState) -> NavState {
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(|digest: &mut Digest<'_>| state.encode(digest));
    let bytes = bytes.into_bytes().expect("the state fits");
    let mut reader = StateReader::new(&bytes, 1 << 20).expect("a reader");
    NavState::decode(&mut reader).expect("the state decodes")
}

fn round(corners: &[Vector3]) -> bool {
    corners.iter().any(|c| c.z > n(32))
}

/// Each tile's bytes and identity.
fn tiles(level: &FixedLevel, gates: &[NavGate]) -> BTreeMap<[i32; 2], (Vec<u8>, TileId)> {
    let mut mesh = mesh(level, gates);
    let coords: Vec<[i32; 2]> = mesh.tiles().map(|t| t.coord).collect();
    coords
        .into_iter()
        .map(|coord| {
            let bytes = mesh.tile(coord).expect("usable").to_bytes();
            let identity = mesh
                .price(NavLevel::new(level).with_gates(gates), coord)
                .identity;
            (coord, (bytes, identity))
        })
        .collect()
}

fn with(pieces: &[Piece], extra: Piece) -> FixedLevel {
    let mut all = pieces.to_vec();
    all.push(extra);
    FixedLevel::assemble(&all)
}

/// The answers about the thin gate's ground the leaf must not change.
fn thin_answers(mesh: &mut NavMesh) -> (bool, Vec<Vector3>, Vec<u16>, PathOutcome, bool) {
    mesh.set_gate_open(DOOR, false);
    let (west, east) = across(n(27));
    let default = mesh.path(west, east, LIMIT).expect("a path");
    let opener = mesh
        .path_filtered(west, east, LIMIT, &NavFilter::new().opens_gates(n(1)))
        .expect("a path");
    let point = mesh
        .nearest_point(Vector3::new(ratio(41, 2), Number::ZERO, n(27)))
        .expect("the thin gate's ground");
    (
        round(&default.corners),
        opener.corners.clone(),
        opener.crossings.iter().map(|c| c.gate).collect(),
        default.outcome,
        point.gate == Some(THIN),
    )
}

#[test]
fn a_rule_changes_and_reads_a_gates_lock() {
    let gates = all_gates();
    let level = gate_rooms(false, true);
    let mut mesh = mesh(&level, &gates);
    // The other doorways are shut and locked with a number no filter holds.
    for other in [DOOR, THIN] {
        mesh.set_gate_open(other, false);
        mesh.set_gate_lock(other, 99);
    }
    let (west, east) = across(n(18));
    let old_key = NavFilter::new().opens_gates(n(1)).key(LOCK);
    let held_old = mesh
        .path_filtered(west, east, LIMIT, &old_key)
        .expect("a path");
    let held_new = {
        // A path found under the new key before the change goes another way.
        let both = NavFilter::new().opens_gates(n(1)).key(LOCK).key(LOCK + 1);
        mesh.path_filtered(west, east, LIMIT, &both)
            .expect("a path")
    };
    assert_eq!(held_old.crossings[0].gate, LOCKED);
    let generation = mesh.state().gate(LOCKED).expect("declared").generation;
    let before = mesh.state().clone();
    assert!(mesh.set_gate_lock(LOCKED, LOCK + 1));
    let state = mesh.state().gate(LOCKED).expect("declared");
    assert!(state.generation > generation);
    assert_eq!(
        (state.kind, state.lock, state.open),
        (gates[1].kind, LOCK + 1, false)
    );
    assert!(
        mesh.next_corner(&held_old, west, n(1)).is_err(),
        "the old key still passes"
    );
    assert!(
        mesh.next_corner(&held_new, west, n(1)).is_ok(),
        "the new key went stale"
    );
    let again = mesh
        .path_filtered(west, east, LIMIT, &old_key)
        .expect("a path");
    assert!(
        again.is_complete() && again.crossings.is_empty(),
        "{again:?}"
    );
    assert!(round(&again.corners), "{:?}", again.corners);
    // Open, a change of lock makes no held path stale.
    mesh.set_gate_open(LOCKED, true);
    let open_path = mesh.path(west, east, LIMIT).expect("a path");
    mesh.set_gate_lock(LOCKED, 0);
    assert!(mesh.next_corner(&open_path, west, n(1)).is_ok());
    // A rule reads each gate as last set, and a rewind restores the lock.
    for gate in &gates {
        let state = mesh.state().gate(gate.id).expect("declared");
        assert_eq!(state.kind, gate.kind);
    }
    assert_eq!(
        mesh.state().gate(LOCKED).map(|g| (g.lock, g.open)),
        Some((0, true))
    );
    assert_eq!(
        mesh.state().gate(DOOR).map(|g| (g.open, g.lock)),
        Some((false, 99))
    );
    let restored = decoded(&before);
    assert_eq!(restored.gate(LOCKED).map(|g| g.lock), Some(LOCK));
    mesh.restore(&restored);
    assert_eq!(mesh.state().gate(LOCKED).map(|g| g.lock), Some(LOCK));
}

#[test]
fn the_thin_gate_marks_ground_that_stops_the_default_filter() {
    let gates = all_gates();
    let mut open = mesh(&gate_rooms(false, true), &gates);
    let thin_polys = open
        .tiles()
        .flat_map(|t| t.polygons.iter())
        .filter(|p| p.gate == Some(THIN))
        .count();
    assert!(thin_polys > 0, "the thin gate has no ground");
    let (default_round, opener, crossed, _, on_gate) = thin_answers(&mut open);
    assert!(
        default_round,
        "the default filter crossed the shut thin gate"
    );
    assert!(!round(&opener), "an opener went round: {opener:?}");
    assert_eq!(crossed, [THIN]);
    assert!(on_gate);
    let mut walled = mesh(&gate_rooms(true, true), &gates);
    walled.set_gate_open(DOOR, false);
    let (west, east) = across(n(27));
    assert!(!walled.reachable(west, east));
    // A route under an opener is given Nav gate naming the thin gate.
    let level = gate_rooms(true, true);
    let mut routes = mesh(&level, &gates);
    routes.set_gate_open(DOOR, false);
    let agent = walker();
    let id = StableId(3);
    routes.set_route(
        id,
        RouteRequest::to(east, ratio(1, 4)).with_filter(NavFilter::new().opens_gates(n(1))),
    );
    let mut foot = west;
    let mut named = false;
    for _ in 0..1_000 {
        routes.route_pass(&|_| Some(foot), 10_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        match routes.next_step(id).expect("a route") {
            Next::Gate { gate, .. } => {
                assert_eq!(gate, THIN);
                named = true;
                break;
            }
            Next::Corner { at, .. } => {
                foot = step_toward(&level, &agent, agent.layers, foot, at, n(1) / n(5));
            }
            Next::Searching => {}
            other => panic!("unexpected step {other:?}"),
        }
    }
    assert!(named, "the route never stood at the thin gate");
}

#[test]
fn a_leaf_changes_no_tile_and_a_box_that_reaches_out_does() {
    let gates = all_gates();
    let pieces = gate_room_pieces(false, true);
    let plain = FixedLevel::assemble(&pieces);
    let base = tiles(&plain, &gates);
    let thin = thin_gate();
    // The thin gate's leaf: bounds equal to its box face for face.
    let leafed = with(&pieces, leaf_of(&thin, Vector3::ZERO));
    assert_eq!(tiles(&leafed, &gates), base, "the leaf changed a tile");
    // Adding and removing it, through the leaf rule, changes no generation.
    let mut mesh = mesh(&plain, &gates);
    let (min, max) = (thin.min(), thin.max());
    let level = NavLevel::new(&leafed).with_gates(&gates);
    let generations: Vec<_> = mesh.state().slots().collect();
    assert_eq!(mesh.piece_changed(level, min, max), Vec::<[i32; 2]>::new());
    assert_eq!(mesh.state().slots().collect::<Vec<_>>(), generations);
    assert!(
        mesh.tiles().count() == base.len(),
        "a tile answers as absent"
    );
    // The answers about the thin gate's ground are the same with it standing.
    let mut without = self::mesh(&plain, &gates);
    let mut standing = self::mesh(&leafed, &gates);
    assert_eq!(thin_answers(&mut standing), thin_answers(&mut without));
    // A smaller box inside the open gate's box is that gate's leaf, moved
    // about inside it too.
    let door = room_gates()[0];
    for dz in [Number::ZERO, ratio(1, 2), n(1)] {
        let level = with(&pieces, small_leaf(dz));
        assert_eq!(tiles(&level, &gates), base, "the small leaf at {dz:?}");
        let low = Vector3::new(ratio(81, 4), Number::ZERO, n(5) + ratio(1, 4) + dz);
        let high = Vector3::new(ratio(83, 4), n(2), n(6) + dz);
        assert!(door.holds(low, high));
        assert_eq!(
            mesh.piece_changed(NavLevel::new(&level).with_gates(&gates), low, high),
            Vec::<[i32; 2]>::new()
        );
    }
    // Each, moved so a face lies outside its gate's box, is the level's.
    let out = Vector3::new(Number::ZERO, Number::ZERO, n(2));
    let reaching = with(&pieces, leaf_of(&thin, out));
    let changed = tiles(&reaching, &gates);
    assert_ne!(changed, base);
    let (low, high) = (thin.min() + out, thin.max() + out);
    let touched = mesh.piece_changed(NavLevel::new(&reaching).with_gates(&gates), low, high);
    assert_ne!(touched, Vec::<[i32; 2]>::new());
    let small_out = with(&pieces, small_leaf(ratio(3, 2)));
    assert_ne!(tiles(&small_out, &gates), base);
    let low = Vector3::new(ratio(81, 4), Number::ZERO, n(5) + ratio(1, 4) + ratio(3, 2));
    let high = Vector3::new(ratio(83, 4), n(2), n(6) + ratio(3, 2));
    assert!(!door.holds(low, high));
    assert_ne!(
        mesh.piece_changed(NavLevel::new(&small_out).with_gates(&gates), low, high),
        Vec::<[i32; 2]>::new()
    );
}
