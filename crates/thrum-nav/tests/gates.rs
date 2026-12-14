//! WP7.5: nav gates are ground of their own whose state is nav state: opening
//! and shutting rebuilds no tile, the filter decides who crosses a shut
//! gate, and a route stops at the gate stop until a rule opens it.

use std::collections::BTreeMap;

use thrum_core::{
    StableId,
    profile::{Digest, Number, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_nav::{
    NavFilter, NavGate, NavLevel, NavMesh, NavPath, NavState, Next, NextCorner, PathOutcome,
    RouteRequest, TileBuilder,
};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio, walker},
    mover::step_toward,
    routes::{DOOR, LOCK, LOCKED, across, gate_rooms, room_gates},
};

const LIMIT: usize = 100_000;

fn mesh(level: &FixedLevel, gates: &[NavGate]) -> NavMesh {
    NavMesh::build_whole(
        NavLevel::new(level).with_gates(gates),
        walker(),
        &mut TileBuilder::default(),
    )
}

fn bytes(mesh: &NavMesh) -> BTreeMap<[i32; 2], (Vec<u8>, u32)> {
    mesh.tiles()
        .map(|t| {
            (
                t.coord,
                (t.to_bytes(), mesh.generation(t.coord).unwrap_or(0)),
            )
        })
        .collect()
}

fn reaches(mesh: &NavMesh, coord: [i32; 2], gate: &NavGate) -> bool {
    let ([lx, lz], [hx, hz]) = mesh.agent().padded_bounds(coord);
    let (min, max) = (gate.min(), gate.max());
    min.x <= hx && max.x >= lx && min.z <= hz && max.z >= lz
}

fn encoded(state: &NavState) -> u64 {
    let mut digest = Digest::default();
    state.encode(&mut digest);
    digest.finish()
}

fn decoded(state: &NavState) -> NavState {
    let mut bytes = StateBytes::new(1 << 20);
    bytes.record(|digest: &mut Digest<'_>| state.encode(digest));
    let bytes = bytes.into_bytes().expect("the state fits");
    let mut reader = StateReader::new(&bytes, 1 << 20).expect("a reader");
    NavState::decode(&mut reader).expect("the state decodes")
}

fn gates_crossed(path: &NavPath) -> Vec<u16> {
    path.crossings.iter().map(|c| c.gate).collect()
}

/// Whether the path walks through the corridor north of the wall.
fn round(path: &NavPath) -> bool {
    path.corners.iter().any(|c| c.z > n(32))
}

#[test]
fn a_gates_box_is_ground_of_its_own_and_changes_only_the_tiles_it_reaches() {
    let level = gate_rooms(false, false);
    let gates = room_gates();
    let without = mesh(&level, &[]);
    let with = mesh(&level, &gates);
    let gate_polys: Vec<u16> = with
        .tiles()
        .flat_map(|t| t.polygons.iter().filter_map(|p| p.gate))
        .collect();
    assert!(gate_polys.contains(&DOOR) && gate_polys.contains(&LOCKED));
    for (coord, (old, _)) in bytes(&without) {
        let reached = gates.iter().any(|g| reaches(&with, coord, g));
        let new = with.tile(coord).expect("the same tiles").to_bytes();
        assert_eq!(new != old, reached, "tile {coord:?}");
    }
    // Moving the open gate along its doorway changes exactly the tiles its
    // old and new boxes reach; removing it, those its box reached.
    let mut moved = gates.clone();
    moved[0].center.z = moved[0].center.z - ratio(1, 4);
    let after = mesh(&level, &moved);
    for (coord, (old, _)) in bytes(&with) {
        let reached = reaches(&with, coord, &gates[0]) || reaches(&with, coord, &moved[0]);
        let new = after.tile(coord).expect("the same tiles").to_bytes();
        if !reached {
            assert_eq!(new, old, "tile {coord:?}");
        }
    }
    let removed = mesh(&level, &gates[1..]);
    for (coord, (old, _)) in bytes(&with) {
        let new = removed.tile(coord).expect("the same tiles").to_bytes();
        assert_eq!(
            new != old,
            reaches(&with, coord, &gates[0]),
            "tile {coord:?}"
        );
    }
}

#[test]
fn opening_and_shutting_rebuilds_nothing_and_is_nav_state() {
    let level = gate_rooms(false, false);
    let gates = room_gates();
    let mut mesh = mesh(&level, &gates);
    let tiles = bytes(&mesh);
    let open = mesh.state().clone();
    let generation = mesh.state().gate(DOOR).expect("declared").generation;
    assert!(mesh.set_gate_open(DOOR, false));
    let shut = mesh.state().clone();
    assert_eq!(bytes(&mesh), tiles, "shutting changed a tile");
    assert!(mesh.pending().is_empty(), "shutting queued a tile");
    assert_ne!(encoded(&open), encoded(&shut));
    let after = shut.gate(DOOR).expect("declared");
    assert!(!after.open && after.generation > generation);
    assert!(mesh.set_gate_open(DOOR, true));
    assert!(mesh.state().gate(DOOR).expect("declared").generation > after.generation);
    assert_eq!(bytes(&mesh), tiles, "opening changed a tile");
    // The state decoded from before a change has the gate as it was.
    assert_eq!(decoded(&shut), shut);
    mesh.restore(&decoded(&shut));
    assert!(!mesh.state().gate(DOOR).expect("declared").open);
}

#[test]
fn the_filter_decides_who_crosses_a_shut_gate() {
    let gates = room_gates();
    let level = gate_rooms(false, false);
    let mut mesh = mesh(&level, &gates);
    let (west, east) = across(n(6));
    let ask = |mesh: &NavMesh, filter: &NavFilter| {
        mesh.path_filtered(west, east, LIMIT, filter)
            .expect("a start on the mesh")
    };
    // Open: anyone crosses at no added cost, and the stop is no corner.
    let open = ask(&mesh, &NavFilter::new());
    assert!(open.is_complete() && gates_crossed(&open) == [DOOR]);
    let opener = ask(&mesh, &NavFilter::new().opens_gates(n(5)));
    assert_eq!(opener.cost, open.cost);
    assert!(open.crossings.iter().all(|c| !c.in_corners));
    let straight = (east - west).length();
    assert!(
        open.length() <= straight + ratio(1, 100),
        "{:?}",
        open.corners
    );
    // Shut: the default filter goes round.
    mesh.set_gate_open(DOOR, false);
    let default = ask(&mesh, &NavFilter::new());
    assert!(
        default.is_complete() && round(&default),
        "{:?}",
        default.corners
    );
    // An opener crosses when the added cost is less than the way round, and
    // goes round when it is more.
    let cheap = ask(&mesh, &NavFilter::new().opens_gates(n(5)));
    assert_eq!(gates_crossed(&cheap), [DOOR]);
    assert!(
        cheap.crossings[0].in_corners,
        "a shut gate's stop is a corner"
    );
    assert!(!round(&cheap));
    let dear = ask(&mesh, &NavFilter::new().opens_gates(n(500)));
    assert!(round(&dear), "{:?}", dear.corners);
    // Walled round, the default filter has no way.
    let walled = gate_rooms(true, false);
    let mut shut = self::mesh(&walled, &gates);
    shut.set_gate_open(DOOR, false);
    assert!(!shut.reachable(west, east));
    assert!(shut.reachable_filtered(west, east, &NavFilter::new().opens_gates(n(5))));
    // The locked gate is crossed shut only under an opener that holds its lock.
    let (west, east) = across(n(18));
    let keyed = shut
        .path_filtered(
            west,
            east,
            LIMIT,
            &NavFilter::new().opens_gates(n(1)).key(LOCK),
        )
        .expect("a path");
    assert_eq!(gates_crossed(&keyed), [LOCKED]);
    let keyless = shut
        .path_filtered(west, east, LIMIT, &NavFilter::new().opens_gates(n(1)))
        .expect("a path");
    assert_eq!(gates_crossed(&keyless), [DOOR], "{:?}", keyless.corners);
    let key_alone = shut
        .path_filtered(west, east, LIMIT, &NavFilter::new().key(LOCK))
        .expect("a path");
    assert_eq!(key_alone.outcome, PathOutcome::NoWay);
}

#[test]
fn a_path_goes_stale_only_when_its_gate_refuses_its_filter() {
    let gates = room_gates();
    let level = gate_rooms(false, false);
    let mut mesh = mesh(&level, &gates);
    let (west, east) = across(n(6));
    let plain = mesh.path(west, east, LIMIT).expect("a path");
    let opener = mesh
        .path_filtered(west, east, LIMIT, &NavFilter::new().opens_gates(n(5)))
        .expect("a path");
    mesh.set_gate_open(DOOR, false);
    assert!(
        mesh.next_corner(&plain, west, n(1)).is_err(),
        "a shut gate keeps the path"
    );
    assert!(
        mesh.next_corner(&opener, west, n(1)).is_ok(),
        "an opener's path went stale"
    );
    // Opening makes no held path stale.
    let opener_shut = mesh
        .path_filtered(west, east, LIMIT, &NavFilter::new().opens_gates(n(5)))
        .expect("a path");
    let round = mesh.path(west, east, LIMIT).expect("a path");
    mesh.set_gate_open(DOOR, true);
    assert!(mesh.next_corner(&opener_shut, west, n(1)).is_ok());
    assert!(mesh.next_corner(&round, west, n(1)).is_ok());
    assert!(matches!(
        mesh.next_corner(&round, west, n(1)),
        Ok(NextCorner::Corner { .. })
    ));
}

#[test]
fn a_route_waits_at_the_gate_stop_until_a_rule_opens_the_gate() {
    let gates = room_gates();
    let level = gate_rooms(false, false);
    let mut mesh = mesh(&level, &gates);
    mesh.set_gate_open(DOOR, false);
    let agent = walker();
    let id = StableId(7);
    let (west, east) = across(n(6));
    let mut foot = west;
    mesh.set_route(
        id,
        RouteRequest::to(east, ratio(1, 4)).with_filter(NavFilter::new().opens_gates(n(5))),
    );
    let stride = n(1) / n(5);
    let (mut at_gate, mut served, mut opened_at, mut beyond) = (0, 0, None, false);
    let mut served_at_open = 0;
    for tick in 0..2_000 {
        let report = mesh.route_pass(&|_| Some(foot), 10_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        served += report.served;
        let next = mesh.next_step(id).expect("a route");
        let stop = mesh.route(id).and_then(|r| r.corners_left.first().copied());
        match next {
            Next::Gate { gate, stop } => {
                assert_eq!(gate, DOOR);
                let (dx, dz) = (foot.x - stop.x, foot.z - stop.z);
                assert!(
                    (dx * dx + dz * dz).sqrt() <= agent.radius,
                    "Nav gate before the stop"
                );
                at_gate += 1;
                if at_gate == 5 {
                    // A rule opens the gate after the character has stood there a while.
                    mesh.set_gate_open(DOOR, true);
                    opened_at = Some(tick);
                    served_at_open = served;
                }
            }
            Next::Corner { at, .. } => {
                if opened_at.is_some() {
                    assert!(at.x > n(21) || beyond, "the corner beyond is past the gate");
                    beyond = true;
                } else if mesh.route(id).is_some_and(|r| r.outcome.is_some()) {
                    // Walking up to the gate: the corner is the gate stop.
                    assert!(at.x <= n(20) + ratio(1, 8), "{at:?} {stop:?}");
                }
                foot = step_toward(&level, &agent, agent.layers, foot, at, stride);
            }
            Next::Arrived => break,
            Next::Searching => {}
            other @ (Next::NoWay { .. } | Next::Link { .. }) => {
                panic!("unexpected step {other:?}")
            }
        }
    }
    assert_eq!(at_gate, 5, "the route never stood at the gate");
    assert!(beyond, "the route never walked on");
    assert_eq!(served, served_at_open, "opening the gate cost a search");
    assert_eq!(mesh.next_step(id), Some(Next::Arrived));
    assert!(foot.x > n(30));
}

#[test]
fn an_open_gate_adds_no_corner() {
    let gates = room_gates();
    let level = gate_rooms(false, false);
    let mesh = mesh(&level, &gates);
    let (west, east) = across(n(6));
    let path = mesh.path(west, east, LIMIT).expect("a path");
    assert_eq!(path.corners.len(), 2, "{:?}", path.corners);
    let _: Number = n(0);
}

/// When the route's goal moves, within the tolerance, in a gate case.
#[derive(Clone, Copy, Debug)]
enum Move {
    /// Once the walker has passed this x, on its way to the first goal.
    Passing(Number),
    /// Once the route has given Arrived at the first goal.
    AfterArrived,
}

/// What a walker did after its goal moved within the tolerance past a gate.
#[derive(Debug, Default)]
struct Moved {
    gate_steps: u32,
    gate_early: u32,
    crossed_shut: u32,
    stuck: u32,
    arrived: bool,
}

/// Walk a character under a filter that may open gates to `near`, move its
/// goal to `far` within the tolerance, and give it Nav gate's rule: open
/// the gate after five ticks of Nav gate. With `leaf`, the shut gate's leaf
/// stands as a solid box the walker cannot pass. With `shut_at`, the gate
/// starts open and shuts once the walker passes that x after the move.
/// A goal-moved gate case: the gate, whether the rooms have the third
/// doorway, whether the shut gate's leaf stands, the walker's start, the
/// first and moved goals, the tolerance, when the goal moves, and the x past
/// which an open gate shuts.
struct Case {
    gate: NavGate,
    third: bool,
    leaf: bool,
    start: Vector3,
    near: Vector3,
    far: Vector3,
    tolerance: Number,
    when: Move,
    shut_at: Option<Number>,
}

fn goal_moved_past_a_gate(case: &Case) -> Moved {
    let Case {
        ref gate,
        third,
        leaf,
        start,
        near,
        far,
        tolerance,
        when,
        shut_at,
    } = *case;
    let mut gates = room_gates();
    if !gates.iter().any(|g| g.id == gate.id) {
        gates.push(*gate);
    }
    let mut pieces = thrum_nav_fixtures::routes::gate_room_pieces(false, third);
    let open_level = FixedLevel::assemble(&pieces);
    if leaf {
        pieces.push(thrum_nav_fixtures::routes::leaf_of(gate, Vector3::ZERO));
    }
    let shut_level = FixedLevel::assemble(&pieces);
    let mut mesh = mesh(&open_level, &gates);
    mesh.set_gate_open(gate.id, shut_at.is_some());
    let agent = walker();
    let id = StableId(7);
    let mut foot = start;
    mesh.set_route(
        id,
        RouteRequest::to(near, ratio(1, 4))
            .with_tolerance(tolerance)
            .with_filter(NavFilter::new().opens_gates(n(5))),
    );
    let face = gate.center.x - gate.size.x / n(2);
    let stride = n(1) / n(5);
    let mut out = Moved::default();
    let mut moved = false;
    let mut shut_done = shut_at.is_none();
    for _ in 0..3_000 {
        mesh.route_pass(&|_| Some(foot), 10_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        let next = mesh.next_step(id).expect("a route");
        let trigger = match when {
            Move::Passing(x) => foot.x > x,
            Move::AfterArrived => next == Next::Arrived,
        };
        if !moved && trigger {
            assert!(
                mesh.set_route_goal(id, far),
                "the move is within the tolerance"
            );
            moved = true;
            continue;
        }
        if moved && !shut_done && shut_at.is_some_and(|x| foot.x > x) {
            mesh.set_gate_open(gate.id, false);
            shut_done = true;
            continue;
        }
        let open = mesh.state().gate(gate.id).is_some_and(|g| g.open);
        match next {
            Next::Gate { gate: named, stop } => {
                assert_eq!(named, gate.id);
                assert!(!open, "Nav gate for an open gate");
                if flat(foot, stop) > agent.radius {
                    out.gate_early += 1;
                }
                out.gate_steps += 1;
                if out.gate_steps == 5 {
                    // The game's rule opens the gate, and its leaf swings away.
                    mesh.set_gate_open(gate.id, true);
                }
            }
            Next::Corner { at, .. } => {
                let level = if open { &open_level } else { &shut_level };
                let before = foot;
                foot = step_toward(level, &agent, agent.layers, foot, at, stride);
                if !open && before.x < face && foot.x >= face {
                    out.crossed_shut += 1;
                }
                if moved && flat(before, foot) < ratio(1, 100) {
                    out.stuck += 1;
                }
            }
            Next::Arrived if moved => {
                out.arrived = true;
                break;
            }
            Next::Arrived | Next::Searching => {}
            other @ (Next::NoWay { .. } | Next::Link { .. }) => {
                panic!("unexpected step {other:?}")
            }
        }
    }
    out
}

fn flat(a: Vector3, b: Vector3) -> Number {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

fn assert_stops_then_goes_through(case: &str, out: &Moved) {
    assert!(out.gate_steps >= 5, "{case}: never given Nav gate: {out:?}");
    assert_eq!(
        out.gate_early, 0,
        "{case}: Nav gate before the stop: {out:?}"
    );
    assert_eq!(
        out.crossed_shut, 0,
        "{case}: walked through the shut gate: {out:?}"
    );
    assert!(out.stuck <= 2, "{case}: stood against the gate: {out:?}");
    assert!(
        out.arrived,
        "{case}: never arrived beyond the gate: {out:?}"
    );
}

#[test]
fn a_goal_moved_within_the_tolerance_past_a_shut_gate_still_stops_at_it() {
    let door = room_gates()[0];
    let thin = thrum_nav_fixtures::routes::thin_gate();
    let at = |x: Number, z: Number| Vector3::new(x, Number::ZERO, z);
    for when in [Move::Passing(n(14)), Move::AfterArrived] {
        // The open-filter door, its goal moved 5 m within a 6 m tolerance.
        let out = goal_moved_past_a_gate(&Case {
            gate: door,
            third: false,
            leaf: false,
            start: at(n(8), n(6)),
            near: at(n(18), n(6)),
            far: at(n(23), n(6)),
            tolerance: n(6),
            when,
            shut_at: None,
        });
        assert_stops_then_goes_through(&format!("door {when:?}"), &out);
        // The thin gate with its leaf standing, its goal moved 1.8 m from
        // just in front of the doorway to just beyond, within 2 m.
        let out = goal_moved_past_a_gate(&Case {
            gate: thin,
            third: true,
            leaf: true,
            start: at(n(8), n(27)),
            near: at(ratio(96, 5), n(27)),
            far: at(n(21), n(27)),
            tolerance: n(2),
            when,
            shut_at: None,
        });
        assert_stops_then_goes_through(&format!("thin {when:?}"), &out);
    }
    // Goals nudged across the door at angles and from both sides.
    for (start, near, far) in [
        (
            at(n(8), n(10)),
            at(n(17), n(5) + ratio(1, 2)),
            at(n(24), n(7)),
        ),
        (
            at(n(40), n(4)),
            at(n(23), n(6)),
            at(n(18), n(6) + ratio(1, 2)),
        ),
    ] {
        let out = goal_moved_past_a_gate(&Case {
            gate: door,
            third: false,
            leaf: false,
            start,
            near,
            far,
            tolerance: n(8),
            when: Move::AfterArrived,
            shut_at: None,
        });
        assert_stops_then_goes_through(&format!("door {near:?} to {far:?}"), &out);
    }
}

#[test]
fn a_gate_that_shuts_on_the_straight_way_to_a_moved_goal_is_stopped_at() {
    let door = room_gates()[0];
    let at = |x: Number, z: Number| Vector3::new(x, Number::ZERO, z);
    // The door is open when the goal moves past it, so the walker heads
    // straight for the moved goal; the door shuts before it gets there.
    let out = goal_moved_past_a_gate(&Case {
        gate: door,
        third: false,
        leaf: false,
        start: at(n(8), n(6)),
        near: at(n(18), n(6)),
        far: at(n(23), n(6)),
        tolerance: n(6),
        when: Move::Passing(n(14)),
        shut_at: Some(n(16)),
    });
    assert_stops_then_goes_through("door shut on the way", &out);
}
