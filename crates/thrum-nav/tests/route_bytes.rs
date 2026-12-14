//! WP8.2: decoding a nav state refuses a route the engine could not have
//! made, and no bytes given to the decoder make the route pass panic.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use thrum_core::{
    StableId,
    profile::{
        Digest, Number, StateBytes, StateDecode, StateDecodeError, StateEncode, StateReader,
    },
};
use thrum_nav::{
    BORDER_CELLS, NavFilter, NavGate, NavLevel, NavMesh, NavState, Next, NoStore, RouteRequest,
    TILE_CELLS, TileBuilder,
};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio, v, walker},
    mover::step_toward,
    routes::{DOOR, across, gate_rooms, rest_ground, room_gates},
};

const BUDGET: usize = 1 << 22;

pub(crate) fn encoded(state: &NavState) -> Vec<u8> {
    let mut bytes = StateBytes::new(BUDGET);
    bytes.record(|digest: &mut Digest<'_>| state.encode(digest));
    bytes.into_bytes().expect("the state fits")
}

pub(crate) fn decode(bytes: &[u8]) -> Result<NavState, StateDecodeError> {
    let mut reader = StateReader::new(bytes, BUDGET)?;
    NavState::decode(&mut reader)
}

/// The bytes of a nav state with no tiles and no gates whose one route
/// holds a path written by `held`.
fn one_route(held: impl FnOnce(&mut Digest<'_>)) -> Vec<u8> {
    let zero = Number::ZERO;
    let mut bytes = StateBytes::new(BUDGET);
    bytes.record(|d: &mut Digest<'_>| {
        0u64.encode(d); // tiles
        0u64.encode(d); // queue
        0u64.encode(d); // credit
        0u32.encode(d); // highest tile generation
        0u64.encode(d); // gates
        0u32.encode(d); // highest gate generation
        1u64.encode(d); // routes
        7u128.encode(d);
        [n(4), zero, n(4)].encode(d); // goal
        ratio(1, 4).encode(d); // arrival
        ratio(1, 4).encode(d); // tolerance
        NavFilter::new().encode(d);
        64u32.encode(d); // search limit
        false.encode(d); // suspended
        true.encode(d); // holds a path
        held(d);
        1u32.encode(d); // progress
        0u32.encode(d); // crossings passed
        3u8.encode(d); // Searching
        false.encode(d); // no cursor
        0u128.encode(d);
    });
    bytes.into_bytes().expect("the state fits")
}

/// A held path with the corridor and corners given, complete, with matching tile
/// generations and no crossings.
fn held(corridor: &[([i32; 2], u16)], corners: &[[Number; 3]]) -> impl FnOnce(&mut Digest<'_>) {
    move |d: &mut Digest<'_>| {
        [n(4), Number::ZERO, n(4)].encode(d); // goal
        (corridor.len() as u64).encode(d);
        for (tile, poly) in corridor {
            tile.encode(d);
            poly.encode(d);
        }
        (corners.len() as u64).encode(d);
        for corner in corners {
            corner.encode(d);
        }
        0u8.encode(d); // Complete
        let tiles: std::collections::BTreeSet<_> = corridor.iter().map(|p| p.0).collect();
        (tiles.len() as u64).encode(d);
        for tile in tiles {
            tile.encode(d);
            0u32.encode(d);
        }
        0u64.encode(d); // crossings
        false.encode(d); // no tile has become usable since
    }
}

#[test]
fn a_held_path_with_no_corners_or_an_empty_corridor_is_refused() {
    let zero = Number::ZERO;
    let corners = [[n(1), zero, n(1)], [n(4), zero, n(4)]];
    // The same bytes with a corridor and two corners decode: the layout is right.
    let good = one_route(held(&[([0, 0], 0)], &corners));
    let state = decode(&good).expect("a route the engine could have made");
    assert_eq!(encoded(&state), good);
    for (what, bytes) in [
        ("no corners", one_route(held(&[([0, 0], 0)], &[]))),
        ("one corner", one_route(held(&[([0, 0], 0)], &corners[..1]))),
        ("an empty corridor", one_route(held(&[], &corners))),
    ] {
        let result = catch_unwind(|| decode(&bytes));
        let result = result.unwrap_or_else(|_| panic!("{what}: the decoder panicked"));
        assert!(
            matches!(result, Err(StateDecodeError::Invalid)),
            "{what}: {:?}",
            result.map(|_| ())
        );
    }
}

#[test]
fn usable_tiles_must_fit_the_padded_grid_on_both_axes() {
    let agent = walker().with_cell_divisions(64).unwrap();
    let level = rest_ground();
    let level = NavLevel::new(&level);
    let mut mesh = NavMesh::new(agent);
    let border = agent.cell_divisions + BORDER_CELLS;
    let first = (i32::MIN + border) / TILE_CELLS;
    let last = (i32::MAX - border) / TILE_CELLS - 1;
    let extremes = [[first, last], [last, first]];
    mesh.want(extremes);
    assert_eq!(mesh.build_pending(level, &mut TileBuilder::default()), 2);
    let bytes = encoded(mesh.state());
    for (slot, coord) in extremes.into_iter().enumerate() {
        for (axis, valid) in coord.into_iter().enumerate() {
            let offset = size_of::<u64>() + slot * 13 + axis * size_of::<i32>();
            assert_eq!(bytes[offset..offset + 4], valid.to_le_bytes());
            for beyond in [first - 1, last + 1, i32::MIN, i32::MAX] {
                let mut damaged = bytes.clone();
                damaged[offset..offset + 4].copy_from_slice(&beyond.to_le_bytes());
                assert!(
                    matches!(decode(&damaged), Err(StateDecodeError::Invalid)),
                    "slot {slot}, axis {axis}, coordinate {beyond}"
                );
            }
        }
    }

    let restored = decode(&bytes).unwrap();
    assert_eq!(encoded(&restored), bytes);
    mesh.empty_cache();
    mesh.restore(&restored);
    mesh.ready(level, &NoStore, |jobs, build| {
        jobs.iter_mut().for_each(build);
    });
    for coord in extremes {
        assert!(mesh.tile(coord).is_some(), "{coord:?}");
    }
}

#[test]
fn held_route_progress_must_point_to_a_corner_after_the_start() {
    let level = rest_ground();
    let level = NavLevel::new(&level);
    let mut mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    let start = v(n(4), Number::ZERO, n(6));
    let goal = v(n(36), Number::ZERO, n(8));
    let pass = |mesh: &mut NavMesh| {
        mesh.route_pass(&|_| Some(start), 10_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
    };
    mesh.set_route(CORNER, RouteRequest::to(goal, ratio(1, 4)));
    pass(&mut mesh);
    assert_eq!(mesh.next_step(CORNER), Some(Next::Searching));
    let remaining = mesh.route(CORNER).unwrap().corners_left.len();
    assert!(remaining > 1, "the route must turn before the goal");
    let bytes = encoded(mesh.state());
    // The only route ends with progress, crossings passed and Searching,
    // then the nav state ends with the cursor flag and identity.
    let offset = bytes.len() - (2 * size_of::<u32>() + 2 + size_of::<u128>());
    assert_eq!(bytes[offset..offset + 4], 1u32.to_le_bytes());
    let count = u32::try_from(remaining + 1).unwrap();
    for progress in [0, count, count + 1, u32::MAX] {
        let mut damaged = bytes.clone();
        damaged[offset..offset + 4].copy_from_slice(&progress.to_le_bytes());
        assert!(
            matches!(decode(&damaged), Err(StateDecodeError::Invalid)),
            "progress {progress} with {count} corners"
        );
    }

    pass(&mut mesh);
    let before = mesh.next_step(CORNER);
    assert!(
        matches!(before, Some(Next::Corner { at, last: false }) if at.x < n(24) && at.z > start.z),
        "expected the walker to approach the doorway, got {before:?}"
    );
    let restored = decode(&bytes).unwrap();
    assert_eq!(encoded(&restored), bytes);
    mesh.restore(&restored);
    mesh.ready(level, &NoStore, |jobs, build| {
        jobs.iter_mut().for_each(build);
    });
    pass(&mut mesh);
    assert_eq!(mesh.next_step(CORNER), before);
}

/// The gate level with its door shut, and five routes, one at each next
/// step: Corner, Nav gate, Arrived, Searching and No way.
struct Scene {
    level: FixedLevel,
    gates: Vec<NavGate>,
    mesh: NavMesh,
    places: BTreeMap<StableId, Vector3>,
}

const CORNER: StableId = StableId(1);
const GATE: StableId = StableId(2);
const ARRIVED: StableId = StableId(3);
const NO_WAY: StableId = StableId(4);
const SEARCHING: StableId = StableId(5);

fn nav<'a>(level: &'a FixedLevel, gates: &'a [NavGate]) -> NavLevel<'a> {
    NavLevel::new(level).with_gates(gates)
}

impl Scene {
    fn new() -> Self {
        let level = gate_rooms(true, false);
        let gates = room_gates();
        let mut mesh =
            NavMesh::build_whole(nav(&level, &gates), walker(), &mut TileBuilder::default());
        mesh.set_gate_open(DOOR, false);
        let opener = NavFilter::new().opens_gates(n(5));
        let (west, east) = across(n(6));
        let mut places = BTreeMap::new();
        let arrival = ratio(1, 4);
        places.insert(CORNER, west + v(Number::ZERO, Number::ZERO, n(2)));
        mesh.set_route(
            CORNER,
            RouteRequest::to(east, arrival).with_filter(opener.clone()),
        );
        places.insert(GATE, west);
        mesh.set_route(GATE, RouteRequest::to(east, arrival).with_filter(opener));
        let home = v(n(10), Number::ZERO, n(30));
        places.insert(ARRIVED, home);
        mesh.set_route(ARRIVED, RouteRequest::to(home, arrival));
        places.insert(NO_WAY, v(n(8), Number::ZERO, n(18)));
        mesh.set_route(
            NO_WAY,
            RouteRequest::to(v(n(34), Number::ZERO, n(18)), arrival),
        );
        let mut scene = Self {
            level,
            gates,
            mesh,
            places,
        };
        let done = |scene: &Scene| {
            matches!(scene.mesh.next_step(CORNER), Some(Next::Corner { .. }))
                && matches!(scene.mesh.next_step(GATE), Some(Next::Gate { .. }))
                && scene.mesh.next_step(ARRIVED) == Some(Next::Arrived)
                && matches!(scene.mesh.next_step(NO_WAY), Some(Next::NoWay { .. }))
        };
        let mut ticks = 0;
        while !done(&scene) {
            ticks += 1;
            assert!(ticks < 4_000, "the routes never reached their steps");
            scene.tick();
        }
        scene
            .places
            .insert(SEARCHING, v(n(30), Number::ZERO, n(30)));
        scene.mesh.set_route(
            SEARCHING,
            RouteRequest::to(v(n(4), Number::ZERO, n(4)), arrival),
        );
        scene
    }

    /// One route pass, then a move for each character given a corner, but
    /// the one kept at Corner.
    fn tick(&mut self) {
        let places = self.places.clone();
        self.mesh
            .route_pass(&|id| places.get(&id).copied(), 10_000, |jobs, run| {
                jobs.iter_mut().for_each(run);
            });
        let agent = walker();
        for (id, place) in &mut self.places {
            if *id == CORNER {
                continue;
            }
            if let Some(Next::Corner { at, .. }) = self.mesh.next_step(*id) {
                *place = step_toward(&self.level, &agent, agent.layers, *place, at, n(1) / n(5));
            }
        }
    }
}

#[test]
fn no_bytes_given_to_the_decoder_make_the_route_pass_panic() {
    let mut scene = Scene::new();
    let state = scene.mesh.state().clone();
    let steps: Vec<Option<Next>> = [CORNER, GATE, ARRIVED, SEARCHING, NO_WAY]
        .iter()
        .map(|id| scene.mesh.next_step(*id))
        .collect();
    assert!(matches!(steps[0], Some(Next::Corner { .. })));
    assert!(matches!(steps[1], Some(Next::Gate { .. })));
    assert_eq!(steps[2], Some(Next::Arrived));
    assert_eq!(steps[3], Some(Next::Searching));
    assert!(matches!(steps[4], Some(Next::NoWay { .. })));
    let gate_route = scene.mesh.route(GATE).expect("the route at the gate");
    assert!(
        gate_route.corners_left.len() >= 2,
        "the route at the gate holds no way past it"
    );
    let bytes = encoded(&state);
    let unchanged = decode(&bytes).expect("the unchanged bytes decode");
    assert_eq!(
        encoded(&unchanged),
        bytes,
        "the unchanged bytes do not round trip"
    );

    let Scene {
        level,
        gates,
        mesh,
        places,
    } = &mut scene;
    let places = &*places;
    let (mut refused, mut ran) = (0usize, 0usize);
    let mut case = |what: &str, bytes: &[u8]| {
        let outcome = catch_unwind(AssertUnwindSafe(|| match decode(bytes) {
            Err(_) => false,
            Ok(state) => {
                mesh.restore(&state);
                mesh.ready(nav(level, gates), &NoStore, |jobs, build| {
                    jobs.iter_mut().for_each(build);
                });
                mesh.route_pass(&|id| places.get(&id).copied(), 10_000, |jobs, run| {
                    jobs.iter_mut().for_each(run);
                });
                true
            }
        }));
        match outcome {
            Ok(true) => ran += 1,
            Ok(false) => refused += 1,
            Err(cause) => std::panic::resume_unwind(Box::new(format!("{what}: {cause:?}"))),
        }
    };
    let mut changed = bytes.clone();
    for i in 0..bytes.len() {
        for value in [0u8, 255, bytes[i].wrapping_add(1)] {
            changed[i] = value;
            case(&format!("byte {i} set to {value}"), &changed);
        }
        changed[i] = bytes[i];
    }
    for length in 0..bytes.len() {
        case(&format!("cut to {length} bytes"), &bytes[..length]);
    }
    println!(
        "{} bytes, {} cases: {refused} refused, {ran} decoded and passed",
        bytes.len(),
        bytes.len() * 4
    );
    assert_eq!(refused + ran, bytes.len() * 4);
    assert!(ran > 0 && refused > 0);
}

#[test]
fn restored_crossings_must_name_a_segment_and_a_corridor_transition() {
    let mut scene = Scene::new();
    for id in [CORNER, ARRIVED, NO_WAY, SEARCHING] {
        assert!(scene.mesh.clear_route(id));
    }
    let (west, east) = across(n(6));
    let path = scene
        .mesh
        .path_filtered(west, east, 10_000, &NavFilter::new().opens_gates(n(5)))
        .unwrap();
    assert_eq!(path.crossings.len(), 1);
    let crossing = &path.crossings[0];
    assert!(crossing.in_corners);
    let gate = Next::Gate {
        gate: DOOR,
        stop: crossing.stop,
    };
    assert_eq!(scene.mesh.next_step(GATE), Some(gate));

    let bytes = encoded(scene.mesh.state());
    // After the crossing come mesh_changed, progress, passed, Next::Gate and the cursor.
    let mut step = StateBytes::new(BUDGET);
    step.record(|d| gate.encode(d));
    let passed = bytes.len() - (4 + step.into_bytes().unwrap().len() + 1 + 16);
    let entry = passed - 4 - 1 - 4;
    let index = entry - 4;
    let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    assert_eq!(word(index) as usize, crossing.corner - 1);
    assert_eq!(word(entry) as usize, crossing.entry);
    assert_eq!(word(passed), 0);
    // The encoded stop immediately precedes the segment index. Keep the
    // indices valid and move only the stop, along and across the segment.
    let stop = crossing.stop;
    for (axis, original, bad) in [
        (0, stop.x, west.x - n(1)),
        (0, stop.x, east.x + n(1)),
        (0, stop.x, n(80)),
        (1, stop.y, stop.y + ratio(1, 4)),
        (2, stop.z, stop.z - ratio(1, 4)),
    ] {
        let offset = index - 12 + axis * 4;
        assert_eq!(word(offset), original.to_bits());
        let mut damaged = bytes.clone();
        damaged[offset..offset + 4].copy_from_slice(&bad.to_bits().to_le_bytes());
        assert!(
            matches!(decode(&damaged), Err(StateDecodeError::Invalid)),
            "axis {axis}, value {bad:?}"
        );
    }
    for (offset, bound) in [
        (index, path.corners.len() - 1),
        (entry, path.corridor.len()),
        (passed, 1),
    ] {
        let bound = u32::try_from(bound).unwrap();
        for bad in [0, bound, bound + 1, u32::MAX] {
            if bad == word(offset) {
                continue;
            }
            let mut damaged = bytes.clone();
            damaged[offset..offset + 4].copy_from_slice(&bad.to_le_bytes());
            assert!(
                matches!(decode(&damaged), Err(StateDecodeError::Invalid)),
                "offset {offset}, value {bad}"
            );
        }
    }

    let restored = decode(&bytes).unwrap();
    assert_eq!(encoded(&restored), bytes);
    scene.mesh.restore(&restored);
    scene
        .mesh
        .ready(nav(&scene.level, &scene.gates), &NoStore, |jobs, build| {
            jobs.iter_mut().for_each(build);
        });
    for _ in 0..3 {
        scene.tick();
        assert_eq!(scene.mesh.next_step(GATE), Some(gate));
    }
    scene.mesh.set_gate_open(DOOR, true);
    scene.tick();
    assert!(
        matches!(scene.mesh.next_step(GATE), Some(Next::Corner { at, last: true }) if at.x == east.x && at.z == east.z)
    );
}

#[test]
fn held_generations_must_cover_exactly_the_corridor_tiles() {
    let level = rest_ground();
    let nav = NavLevel::new(&level);
    let mut mesh = NavMesh::build_whole(nav, walker(), &mut TileBuilder::default());
    let start = v(n(4), Number::ZERO, n(6));
    let goal = v(n(36), Number::ZERO, n(8));
    let pass = |mesh: &mut NavMesh| {
        mesh.route_pass(&|_| Some(start), 10_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        })
        .served_routes
    };
    mesh.set_route(CORNER, RouteRequest::to(goal, ratio(1, 4)));
    assert_eq!(pass(&mut mesh), [CORNER]);
    let bytes = encoded(mesh.state());
    let keys = mesh.long_path(start, goal, 4096).unwrap().generations;
    assert_eq!(keys[0].0, [0, 0]);
    assert_eq!(keys[1].0, [0, 1]);
    // Empty crossings, mesh_changed, progress, passed, Searching and cursor.
    let end = bytes.len() - (8 + 1 + 4 + 4 + 1 + 1 + 16);
    let begin = end - 8 - keys.len() * 20;
    let replace = |entries: &[([i32; 2], u32)]| {
        let mut field = StateBytes::new(BUDGET);
        field.record(|d| {
            (entries.len() as u64).encode(d);
            for (tile, generation) in entries {
                tile.encode(d);
                generation.encode(d);
            }
        });
        let mut saved = bytes.clone();
        saved.splice(begin..end, field.into_bytes().unwrap());
        saved
    };
    assert_eq!(replace(&keys), bytes);
    for i in 0..keys.len() {
        let mut duplicate = keys.clone();
        duplicate[i] = keys[(i + 1) % keys.len()];
        let mut missing = keys.clone();
        missing.remove(i);
        let mut swapped = keys.clone();
        swapped.swap(i, (i + 1) % keys.len());
        for damaged in [duplicate, missing, swapped] {
            assert!(
                matches!(decode(&replace(&damaged)), Err(StateDecodeError::Invalid)),
                "slot {i}: {damaged:?}"
            );
        }
    }
    let mut extra = keys.clone();
    extra.push(([5, 0], 0));
    let mut substituted = keys.clone();
    substituted[1].0 = [1, 0];
    for damaged in [vec![], extra, substituted] {
        assert!(
            matches!(decode(&replace(&damaged)), Err(StateDecodeError::Invalid)),
            "{damaged:?}"
        );
    }
    let state = decode(&bytes).unwrap();
    assert_eq!(encoded(&state), bytes);
    mesh.restore(&state);
    mesh.ready(nav, &NoStore, |jobs, build| jobs.iter_mut().for_each(build));
    let at = v(n(3), Number::ZERO, n(3));
    assert_eq!(mesh.level_changed(at, at), [[0, 0]]);
    assert_eq!(pass(&mut mesh), []);
    assert_eq!(mesh.next_step(CORNER), Some(Next::Searching));
    let stale = encoded(mesh.state());
    mesh.restore(&decode(&stale).unwrap());
    mesh.ready(nav, &NoStore, |jobs, build| jobs.iter_mut().for_each(build));
    mesh.build_pending(nav, &mut TileBuilder::default());
    assert_eq!(pass(&mut mesh), [CORNER]);
    assert_eq!(pass(&mut mesh), []);
    assert!(matches!(mesh.next_step(CORNER), Some(Next::Corner { .. })));
}

#[test]
fn two_gates_on_one_stretch_survive_restore() {
    let level = gate_rooms(true, false);
    let mut gates = room_gates();
    let mut second = gates[0];
    second.id = 9;
    second.center.x = ratio(53, 2);
    second.size.z = n(10);
    gates.push(second);
    let nav = nav(&level, &gates);
    let (west, mut east) = across(n(6));
    east.z = east.z + ratio(1, 3);
    let mut mesh = NavMesh::build_whole(nav, walker(), &mut TileBuilder::default());
    let filter = NavFilter::new().opens_gates(n(1));
    for id in [DOOR, second.id] {
        mesh.set_gate_open(id, false);
    }
    let path = mesh.long_path_filtered(west, east, 4096, &filter).unwrap();
    assert_eq!(path.crossings.len(), 2);
    assert_eq!(path.corners.len(), 4);
    mesh.set_route(
        GATE,
        RouteRequest::to(east, ratio(1, 4)).with_filter(filter),
    );
    let pass = |mesh: &mut NavMesh, foot| {
        mesh.route_pass(&|_| Some(foot), 10_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        mesh.next_step(GATE)
    };
    assert_eq!(pass(&mut mesh, west), Some(Next::Searching));
    for crossing in &path.crossings {
        let bytes = encoded(mesh.state());
        // Both components are in bounds, but they name different fractions
        // of the diagonal stretch. Change only the stored z coordinate.
        let stop = crossing.stop;
        assert!(stop.z > west.z && stop.z < east.z);
        let mut field = StateBytes::new(BUDGET);
        field.record(|d| [stop.x, stop.y, stop.z].encode(d));
        let field = field.into_bytes().unwrap();
        let start = bytes.windows(field.len()).position(|w| w == field).unwrap();
        let mut damaged = bytes.clone();
        let end = start + field.len();
        damaged[end - 4..end].copy_from_slice(&west.z.to_bits().to_le_bytes());
        assert!(matches!(decode(&damaged), Err(StateDecodeError::Invalid)));
        let state = decode(&bytes).unwrap();
        assert_eq!(encoded(&state), bytes);
        mesh.restore(&state);
        mesh.ready(nav, &NoStore, |jobs, build| jobs.iter_mut().for_each(build));
        for _ in 0..3 {
            assert_eq!(
                pass(&mut mesh, crossing.stop),
                Some(Next::Gate {
                    gate: crossing.gate,
                    stop: crossing.stop
                })
            );
        }
        mesh.set_gate_open(crossing.gate, true);
        assert!(matches!(
            pass(&mut mesh, crossing.stop),
            Some(Next::Corner { .. })
        ));
    }
    assert!(matches!(
        mesh.next_step(GATE),
        Some(Next::Corner { last: true, .. })
    ));
}

#[test]
fn restored_stops_must_match_the_gate_entry_before_walking() {
    let mut scene = Scene::new();
    let Some(Next::Gate { gate, stop }) = scene.mesh.next_step(GATE) else {
        panic!("walker should be waiting at the gate");
    };
    assert_eq!(stop.x, n(20));
    let bytes = encoded(scene.mesh.state());
    let mut field = StateBytes::new(BUDGET);
    field.record(|d| [stop.x, stop.y, stop.z].encode(d));
    let field = field.into_bytes().unwrap();
    let offset = bytes.windows(field.len()).position(|w| w == field).unwrap() + 8;
    let places = scene.places.clone();
    for x in [stop.x, ratio(255, 8), n(24), n(19), n(21), n(8), n(34)] {
        let mut saved = bytes.clone();
        saved[offset..offset + 4].copy_from_slice(&x.to_bits().to_le_bytes());
        scene.places.clone_from(&places);
        scene.mesh.restore(&decode(&saved).unwrap());
        scene
            .mesh
            .ready(nav(&scene.level, &scene.gates), &NoStore, |jobs, build| {
                jobs.iter_mut().for_each(build);
            });
        if x == stop.x {
            assert_eq!(encoded(scene.mesh.state()), bytes);
        } else {
            assert_eq!(
                scene.mesh.next_step(GATE),
                Some(Next::Searching),
                "stop {x:?}"
            );
            assert_eq!(scene.mesh.route(GATE).unwrap().corners_left, []);
            assert_eq!(scene.mesh.next_step(ARRIVED), Some(Next::Arrived));
        }
        for tick in 0..70 {
            scene.tick();
            assert!(scene.places[&GATE].x < stop.x, "stop {x:?}, tick {tick}");
            if tick > 0 {
                assert_eq!(scene.mesh.next_step(GATE), Some(Next::Gate { gate, stop }));
            }
        }
        scene.mesh.set_gate_open(gate, true);
        for _ in 0..16 {
            scene.tick();
        }
        assert!(scene.places[&GATE].x > n(21));
    }
}

#[test]
fn a_stale_entry_and_a_previous_gate_step_survive_restore() {
    let mut scene = Scene::new();
    let Some(step @ Next::Gate { stop, .. }) = scene.mesh.next_step(GATE) else {
        panic!("walker should be waiting at the gate");
    };
    let original = encoded(scene.mesh.state());
    let restore = |scene: &mut Scene, bytes: &[u8]| {
        scene.mesh.restore(&decode(bytes).unwrap());
        scene
            .mesh
            .ready(nav(&scene.level, &scene.gates), &NoStore, |jobs, build| {
                jobs.iter_mut().for_each(build);
            });
        assert_eq!(encoded(scene.mesh.state()), bytes);
    };
    assert!(scene.mesh.level_changed(stop, stop).contains(&[2, 0]));
    let stale = encoded(scene.mesh.state());
    restore(&mut scene, &stale);
    let at = scene.places[&GATE];
    scene.tick();
    assert_eq!(scene.places[&GATE], at);
    scene
        .mesh
        .build_pending(nav(&scene.level, &scene.gates), &mut TileBuilder::default());
    scene.tick();
    scene.tick();
    assert_eq!(scene.mesh.next_step(GATE), Some(step));

    restore(&mut scene, &original);
    // The new goal is on the approach side. The pass that serves the new
    // path still gives the old gate step even though the path has no gate.
    let (west, _) = across(n(6));
    assert!(scene.mesh.set_route_goal(GATE, west));
    scene.tick();
    assert_eq!(scene.mesh.next_step(GATE), Some(step));
    let served = encoded(scene.mesh.state());
    restore(&mut scene, &served);
    scene.tick();
    assert!(
        matches!(scene.mesh.next_step(GATE),Some(Next::Corner { at,last:true }) if at.x == west.x)
    );
}
