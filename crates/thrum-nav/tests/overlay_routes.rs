//! WP7.6: the overlay geometry gives each polygon's nav area, every nav gate
//! once in its state, and the routes of named characters; listing changes
//! nothing.

use std::collections::BTreeMap;

use thrum_core::StableId;
use thrum_nav::{NavLevel, NavMesh, Next, RouteRequest, TileBuilder};

use thrum_nav_fixtures::{
    levels::{n, ratio, walker},
    routes::{
        DOOR, LOCK, LOCKED, ROAD_AREA, STRIP_AREA, across, area_agent, area_ground, gate_rooms,
        room_gates, strip_box,
    },
};

fn range(mesh: &NavMesh) -> ([i32; 2], [i32; 2]) {
    let coords: Vec<[i32; 2]> = mesh.tiles().map(|t| t.coord).collect();
    let low = coords
        .iter()
        .fold([i32::MAX; 2], |m, c| [m[0].min(c[0]), m[1].min(c[1])]);
    let high = coords
        .iter()
        .fold([i32::MIN; 2], |m, c| [m[0].max(c[0]), m[1].max(c[1])]);
    (low, high)
}

fn bytes(mesh: &NavMesh) -> BTreeMap<[i32; 2], Vec<u8>> {
    mesh.tiles().map(|t| (t.coord, t.to_bytes())).collect()
}

#[test]
fn the_overlay_gives_each_polygons_area() {
    let level = area_ground(false);
    let strip = [strip_box()];
    let nav = NavLevel::new(&level).with_area_boxes(&strip);
    let mesh = NavMesh::build_whole(nav, area_agent(), &mut TileBuilder::default());
    let (low, high) = range(&mesh);
    let geometry = mesh.overlay_with(nav, low, high, None, &[]);
    let total: usize = mesh.tiles().map(|t| t.polygons.len()).sum();
    assert_eq!(geometry.polygons.len(), total);
    for polygon in &geometry.polygons {
        let tile = mesh.tile(polygon.poly.tile).expect("usable");
        let held = &tile.polygons[usize::from(polygon.poly.poly)];
        assert_eq!((polygon.area, polygon.gate), (held.area, held.gate));
    }
    for area in [0, STRIP_AREA, ROAD_AREA] {
        assert!(
            geometry.polygons.iter().any(|p| p.area == area),
            "no polygon of area {area}"
        );
    }
    assert!(geometry.gates.is_empty() && geometry.routes.is_empty());
}

#[test]
fn the_overlay_lists_each_gate_once_and_the_routes_of_named_characters() {
    let level = gate_rooms(false, false);
    let gates = room_gates();
    let nav = NavLevel::new(&level).with_gates(&gates);
    let mut mesh = NavMesh::build_whole(nav, walker(), &mut TileBuilder::default());
    mesh.set_gate_open(DOOR, false);
    mesh.set_gate_lock(DOOR, 7);
    let walking = StableId(5);
    let idle = StableId(6);
    let (west, east) = across(n(6));
    mesh.set_route(walking, RouteRequest::to(east, ratio(1, 4)));
    for _ in 0..2 {
        mesh.route_pass(&|_| Some(west), 100_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
    }
    let state = mesh.state().clone();
    let tiles = bytes(&mesh);
    let (low, high) = range(&mesh);
    let geometry = mesh.overlay_with(nav, low, high, None, &[walking, idle]);
    assert_eq!(mesh.state(), &state, "listing changed the nav state");
    assert_eq!(bytes(&mesh), tiles, "listing changed a tile");
    // Each gate once, its box from the level and its state as last set.
    assert_eq!(
        geometry.gates.iter().map(|g| g.id).collect::<Vec<_>>(),
        [DOOR, LOCKED]
    );
    for gate in &geometry.gates {
        let placed = gates.iter().find(|g| g.id == gate.id).expect("placed");
        assert_eq!(
            (gate.min, gate.max, gate.kind),
            (placed.min(), placed.max(), placed.kind)
        );
    }
    let door = geometry.gates[0];
    assert_eq!((door.lock, door.open), (7, false));
    let locked = geometry.gates[1];
    assert_eq!((locked.lock, locked.open), (LOCK, false));
    // Gate ground is drawn as the gate's.
    assert!(geometry.polygons.iter().any(|p| p.gate == Some(DOOR)));
    assert!(geometry.polygons.iter().any(|p| p.gate == Some(LOCKED)));
    // The walking character's route, and none for the idle one.
    let view = mesh.route(walking).expect("a route");
    let route = &geometry.routes[0];
    assert_eq!(route.id, walking);
    assert_eq!(route.goal, Some(east));
    assert_eq!(route.next, Some(view.next));
    assert!(
        matches!(route.next, Some(Next::Corner { .. })),
        "{:?}",
        route.next
    );
    assert_eq!(route.corners, view.corners_left);
    assert_ne!(route.corners, Vec::<thrum_sim3d::Vector3>::new());
    let none = &geometry.routes[1];
    assert_eq!(
        (none.id, none.goal, none.next, none.corners.len()),
        (idle, None, None, 0)
    );
    // Listing again gives the same.
    assert_eq!(
        mesh.overlay_with(nav, low, high, None, &[walking, idle]),
        geometry
    );
}
