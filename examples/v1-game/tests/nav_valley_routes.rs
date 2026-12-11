//! NAVIGATION WP7.11: the proving ground's navigation selection with the
//! marsh, the fence and the nav gate. The keeper skirts the marsh and passes
//! the nav gate, which its rule opens when it stands there; the stray wades
//! the marsh and walks round the fence. Over the valley's crop, as
//! `nav_valley` reads it.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};
use thrum_core::{StableId, profile::Number};
use thrum_nav::{NavFilter, NavMesh, NavPath, PathOutcome, TileBuilder};
use thrum_sim3d::Vector3;
use v1_game::ForestValley;
use v1_game::navigation::{
    FENCE_GATE, KEEPER, MARSH_AREA, NavValley, RouteValley, RouteWalkers, STRAY, ValleyCrop,
    keeper_filter, stray_filter, walker,
};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/navigation");
const LIMIT: usize = 400_000;
/// Ticks enough for both walkers to arrive at walking pace.
const TICKS: u64 = 60 * 120;

fn crop() -> ValleyCrop {
    ValleyCrop::read(std::path::Path::new(FIXTURE)).expect("valley crop")
}

fn routes() -> (NavValley, RouteValley) {
    let selection = crop().selection().expect("navigation selection");
    let routes = RouteValley::assemble(&selection).expect("route selection");
    (selection, routes)
}

fn whole(routes: &RouteValley, gate_open: bool) -> NavMesh {
    NavMesh::build_whole(
        routes.level(gate_open),
        walker(),
        &mut TileBuilder::default(),
    )
}

/// The nav area and gate of each polygon along a path's corridor.
fn tags(mesh: &NavMesh, path: &NavPath) -> Vec<(u8, Option<u16>)> {
    path.corridor
        .iter()
        .map(|poly| {
            let tile = mesh.tile(poly.tile).expect("a usable tile");
            let polygon = &tile.polygons[usize::from(poly.poly)];
            (polygon.area, polygon.gate)
        })
        .collect()
}

fn path(mesh: &NavMesh, routes: &RouteValley, filter: &NavFilter) -> NavPath {
    mesh.long_path_filtered(routes.from(), routes.to(), LIMIT, filter)
        .expect("both places on the mesh")
}

fn tile_bytes(mesh: &NavMesh) -> BTreeMap<[i32; 2], Vec<u8>> {
    mesh.tiles().map(|t| (t.coord, t.to_bytes())).collect()
}

/// Whether a foot stands more than `margin` inside the marsh's box.
fn inside_marsh(routes: &RouteValley, p: Vector3, margin: Number) -> bool {
    let m = routes.marsh();
    p.x > m.min.x + margin
        && p.x < m.max.x - margin
        && p.z > m.min.z + margin
        && p.z < m.max.z - margin
}

fn flat(a: Vector3, b: Vector3) -> Number {
    ((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)).sqrt()
}

/// Metres of a path's corner line more than `margin` inside the marsh's box,
/// sampled every 5 cm.
fn metres_in_marsh(routes: &RouteValley, corners: &[Vector3], margin: Number) -> Number {
    let step = Number::ONE / Number::from_i32(20);
    let mut samples = 0;
    for pair in corners.windows(2) {
        let d = pair[1] - pair[0];
        let count = (d.length() / step).to_i32().max(1);
        for k in 0..count {
            let q = pair[0] + d * (Number::from_i32(k) / Number::from_i32(count));
            samples += i32::from(inside_marsh(routes, q, margin));
        }
    }
    Number::from_i32(samples) * step
}

#[test]
fn the_mesh_has_marsh_and_gate_ground_and_the_two_filters_part_on_it() {
    let (_, routes) = routes();
    let mesh = whole(&routes, false);
    let polygons: Vec<_> = mesh.tiles().flat_map(|t| t.polygons.iter()).collect();
    assert!(
        polygons.iter().any(|p| p.area == MARSH_AREA),
        "no polygon of the marsh's area"
    );
    assert!(
        polygons.iter().any(|p| p.gate == Some(FENCE_GATE)),
        "no polygon of the nav gate's own"
    );
    let keeper = path(&mesh, &routes, &keeper_filter());
    let stray = path(&mesh, &routes, &stray_filter());
    assert_eq!(
        keeper.outcome,
        PathOutcome::Complete,
        "{:?}",
        keeper.corners
    );
    assert_eq!(stray.outcome, PathOutcome::Complete, "{:?}", stray.corners);
    let keeper_tags = tags(&mesh, &keeper);
    let stray_tags = tags(&mesh, &stray);
    assert!(
        keeper_tags.iter().all(|(area, _)| *area != MARSH_AREA),
        "the keeper's path crosses the marsh: {:?}",
        keeper.corners
    );
    assert!(
        keeper_tags
            .iter()
            .any(|(_, gate)| *gate == Some(FENCE_GATE)),
        "the keeper's path does not pass the gate: {:?}",
        keeper.corners
    );
    assert!(
        stray_tags.iter().any(|(area, _)| *area == MARSH_AREA),
        "the stray's path does not cross the marsh: {:?}",
        stray.corners
    );
    // Across its body, not over a corner: most of the marsh's 12 m width,
    // two metres or more from every edge. The keeper's path keeps out of
    // the box, along its edge at most.
    let waded = metres_in_marsh(&routes, &stray.corners, Number::from_i32(2));
    assert!(
        waded >= Number::from_i32(7),
        "the stray's path is {waded:?} m inside the marsh's body: {:?}",
        stray.corners
    );
    assert_eq!(
        metres_in_marsh(&routes, &keeper.corners, Number::ZERO),
        Number::ZERO,
        "the keeper's path enters the marsh's box: {:?}",
        keeper.corners
    );
    assert!(
        stray_tags.iter().all(|(_, gate)| gate.is_none()),
        "the stray's path crosses the gate's ground: {:?}",
        stray.corners
    );
    assert_eq!(keeper.crossings.len(), 1);
    assert_eq!(keeper.crossings[0].gate, FENCE_GATE);
    // Round the fence's north end: the stray goes further north than the gap.
    let gate = routes.gate();
    assert!(
        stray
            .corners
            .iter()
            .any(|c| c.z > gate.max().z + Number::from_i32(4)),
        "the stray does not walk round the fence: {:?}",
        stray.corners
    );
}

#[test]
fn the_keeper_opens_the_gate_at_its_stop_and_both_walkers_arrive() {
    let (_, routes) = routes();
    let mut walkers = RouteWalkers::new(&routes, &[KEEPER, STRAY]);
    // Ticks the stray's foot is two metres or more inside the marsh.
    let mut stray_waded = 0u64;
    let mut keeper_in_marsh = false;
    // The keeper after its goal moves: where it stood, the ticks it stood
    // with no corner, how far it walked back, and its distance to the new
    // goal half a second on.
    let mut moved_at: Option<(u64, Vector3)> = None;
    let mut stood = 0u64;
    let mut walked_back = Number::ZERO;
    let mut closer_after_half_second = None;
    // The keeper's path runs along the marsh's edge, and its foot turns a
    // corner within a quarter radius: it may brush the edge by half a
    // radius, and go no further in.
    let edge = walker().radius / Number::from_i32(2);
    for _ in 0..TICKS {
        walkers.tick(&routes);
        for w in walkers.walkers() {
            if w.id == STRAY {
                stray_waded += u64::from(inside_marsh(&routes, w.foot, Number::from_i32(2)));
            } else {
                keeper_in_marsh |= inside_marsh(&routes, w.foot, edge);
                if let (None, Some(tick)) = (moved_at, walkers.counts().goal_moved) {
                    moved_at = Some((tick, w.foot));
                }
                if let Some((tick, from)) = moved_at {
                    let since = walkers.ticks() - tick;
                    if since <= 60 && !matches!(w.next, Some(thrum_nav::Next::Corner { .. })) {
                        stood += 1;
                    }
                    walked_back = walked_back.max(from.x - w.foot.x);
                    if since == 30 {
                        closer_after_half_second =
                            Some(flat(from, routes.moved_to()) - flat(w.foot, routes.moved_to()));
                    }
                }
            }
        }
        if walkers.arrived() {
            break;
        }
    }
    let counts = walkers.counts();
    assert!(
        walkers.arrived(),
        "after {} ticks: {:?}",
        walkers.ticks(),
        walkers.walkers()
    );
    // It stood at the gate's stop while its rule unlatched the gate, three
    // quarters of a second, and walked on the tick after it opened.
    assert_eq!(counts.at_gate, 45, "{counts:?}");
    assert_eq!(counts.opened, 1, "{counts:?}");
    assert_eq!(counts.shut, 1, "{counts:?}");
    assert!(!walkers.gate_open());
    // Six metres at walking pace, 2.5 cm a tick, deep in the marsh.
    assert!(stray_waded >= 240, "the stray waded {stray_waded} ticks");
    assert!(!keeper_in_marsh, "the keeper stepped into the marsh");
    // The goal moved once while the keeper walked. It stood with no corner
    // for at most a tenth of a second, walked no way back, and half a second
    // on was nearer the new goal by most of what it walked.
    assert!(counts.goal_moved.is_some(), "the keeper's goal never moved");
    assert!(
        stood <= 6,
        "the keeper stood {stood} ticks after its goal moved"
    );
    assert!(
        walked_back <= Number::ZERO,
        "it walked back {walked_back:?} m"
    );
    let closer = closer_after_half_second.expect("half a second after the move");
    assert!(
        closer >= Number::from_i32(1) / Number::from_i32(2),
        "half a second on it was {closer:?} m nearer its new goal"
    );
    // Opening the gate cost the keeper no second search; its goal's move cost
    // one: three in all.
    assert_eq!(counts.served, 3, "{counts:?}");
    for w in walkers.walkers() {
        let goal = if w.id == KEEPER {
            routes.moved_to()
        } else {
            routes.to()
        };
        assert!(
            flat(w.foot, goal) <= walker().radius,
            "{:?} ended at {:?}",
            w.id,
            w.foot
        );
    }
    // They stand apart at their goals.
    let [a, b] = [walkers.walkers()[0].foot, walkers.walkers()[1].foot];
    assert!(flat(a, b) > walker().radius * Number::from_i32(4));
}

#[test]
fn the_tiles_built_are_the_same_with_one_walker_as_with_both() {
    let (_, routes) = routes();
    let run = |ids: &[StableId]| {
        let mut walkers = RouteWalkers::new(&routes, ids);
        // Up to the tick the routes are set and searched.
        for _ in 0..v1_game::navigation::SET_OFF + 2 {
            walkers.tick(&routes);
        }
        (tile_bytes(walkers.mesh()), walkers.mesh().ready_totals())
    };
    let one = run(&[KEEPER]);
    let both = run(&[KEEPER, STRAY]);
    assert!(!one.0.is_empty());
    assert_eq!(one, both);
    // Both walkers have one nav agent: one mesh serves both filters.
    assert_eq!(
        walker(),
        *RouteWalkers::new(&routes, &[KEEPER, STRAY]).mesh().agent()
    );
}

#[test]
fn shutting_and_opening_the_gate_rebuilds_no_tile() {
    let (_, routes) = routes();
    let mut walkers = RouteWalkers::new(&routes, &[KEEPER, STRAY]);
    for _ in 0..v1_game::navigation::SET_OFF {
        walkers.tick(&routes);
    }
    let bytes = tile_bytes(walkers.mesh());
    let slots: Vec<_> = walkers.mesh().state().slots().collect();
    let built = walkers.mesh().ready_totals();
    for open in [true, false, true, false] {
        walkers.force_gate(&routes, open);
        assert_eq!(
            walkers.mesh().state().gate(FENCE_GATE).map(|g| g.open),
            Some(open)
        );
        assert_eq!(walkers.mesh().state().slots().collect::<Vec<_>>(), slots);
        assert_eq!(tile_bytes(walkers.mesh()), bytes);
    }
    walkers.tick(&routes);
    assert_eq!(walkers.mesh().ready_totals(), built, "a tile was rebuilt");
    // The leaf is the gate's: a whole build is the same with it standing or moved.
    assert_eq!(
        tile_bytes(&whole(&routes, false)),
        tile_bytes(&whole(&routes, true))
    );
}

fn collision_digest(valley: &ForestValley) -> String {
    let level = valley.collision();
    let mut hash = Sha256::new();
    hash.update((level.pieces().len() as u64).to_le_bytes());
    for piece in level.pieces() {
        let (min, max) = piece.world_bounds();
        for v in [min, max] {
            for c in [v.x, v.y, v.z] {
                hash.update(c.to_bits().to_le_bytes());
            }
        }
    }
    for x in (-48..=64).step_by(4) {
        for z in (-40..=48).step_by(4) {
            let h = valley.ground_height(x as f32, z as f32).expect("height");
            hash.update(h.map_or(u32::MAX, f32::to_bits).to_le_bytes());
        }
    }
    format!("{:x}", hash.finalize())
}

fn open_valley(ground: &[u8]) -> ForestValley {
    let manifest = serde_json::json!({
        "schema": 1,
        "ground_sha256": format!("{:x}", Sha256::digest(ground)),
        "cooked_root": "0".repeat(64),
        "cooked_epoch": 1,
        "cooked_generation": 1,
        "landmarks": {},
        "tiles": [{
            "texture": "stone-00-00",
            "min": [-48.0, 0.0, -40.0],
            "max": [64.0, 60.0, 48.0],
            "lods": [{"mesh": "ground-00-00-1", "error_m": 0.0}]
        }],
        "routes": {
            "open-bank": [{"position_m": [0.0, 20.0, 0.0], "target_m": [1.0, 10.0, 1.0]}]
        }
    })
    .to_string();
    ForestValley::open(&manifest, ground).expect("cropped valley")
}

#[test]
fn the_valley_collision_is_the_same_with_the_route_selection_on_and_off() {
    let crop = crop();
    let off = open_valley(&crop.ground);
    let before = collision_digest(&off);
    let on = open_valley(&crop.ground);
    let selection = NavValley::assemble(
        on.ground_piece(),
        &crop.boulders,
        Some(&crop.depths),
        &walker(),
    )
    .expect("navigation selection");
    let routes = RouteValley::assemble(&selection).expect("route selection");
    assert!(routes.fixed(false).pieces().len() > selection.fixed(false).pieces().len());
    assert_eq!(on.collision().pieces().len(), 1);
    assert_eq!(collision_digest(&on), before);
}
