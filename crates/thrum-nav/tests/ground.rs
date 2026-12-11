//! WP7.12: the nearest point says what ground it lies on, and a route is
//! one thing per character whoever reads it.

use thrum_core::{StableId, profile::Number};
use thrum_nav::{NavLevel, NavMesh, Next, RouteRequest, TileBuilder};
use thrum_sim3d::Vector3;

use thrum_nav_fixtures::{
    levels::{n, ratio, walker},
    routes::{
        DOOR, LOCKED, ROAD_AREA, STRIP_AREA, across, area_agent, area_ground, area_points,
        gate_rooms, room_gates, route_goal, route_ground, route_start, strip_box,
    },
};

#[test]
fn the_nearest_point_gives_the_area_of_the_strip_the_road_and_plain_ground() {
    let level = area_ground(false);
    let strip = [strip_box()];
    let mesh = NavMesh::build_whole(
        NavLevel::new(&level).with_area_boxes(&strip),
        area_agent(),
        &mut TileBuilder::default(),
    );
    for (name, point) in area_points() {
        let found = mesh.nearest_point(point);
        let expected = match name {
            "strip" => Some((STRIP_AREA, None)),
            "road" => Some((ROAD_AREA, None)),
            "plain" => Some((0, None)),
            _ => None,
        };
        assert_eq!(found.map(|p| (p.area, p.gate)), expected, "{name}");
    }
}

#[test]
fn the_nearest_point_over_a_gates_ground_names_the_gate_open_or_shut() {
    let level = gate_rooms(false, false);
    let gates = room_gates();
    let mut mesh = NavMesh::build_whole(
        NavLevel::new(&level).with_gates(&gates),
        walker(),
        &mut TileBuilder::default(),
    );
    let plain_mesh =
        NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
    let over = |gate: u16| {
        let z = if gate == DOOR { n(6) } else { n(18) };
        Vector3::new(ratio(41, 2), Number::ZERO, z)
    };
    for gate in [DOOR, LOCKED] {
        let without = plain_mesh
            .nearest_point(over(gate))
            .expect("ground without the gate");
        for open in [true, false] {
            mesh.set_gate_open(gate, open);
            let found = mesh.nearest_point(over(gate)).expect("the gate's ground");
            assert_eq!(found.gate, Some(gate), "gate {gate} open {open}");
            assert_eq!(found.area, without.area, "gate {gate} open {open}");
        }
    }
    // Plain ground beside the wall is no gate's.
    let (west, _) = across(n(6));
    let found = mesh.nearest_point(west).expect("plain ground");
    assert_eq!((found.area, found.gate), (0, None));
    assert_eq!(
        mesh.nearest_point(Vector3::new(n(500), Number::ZERO, n(500))),
        None
    );
}

#[test]
fn two_callers_read_one_route_and_a_second_route_replaces_the_first() {
    let level = route_ground();
    let mut mesh =
        NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
    let id = StableId(4);
    mesh.set_route(id, RouteRequest::to(route_goal(), ratio(1, 4)));
    let foot = route_start();
    for _ in 0..2 {
        mesh.route_pass(&|_| Some(foot), 100_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
    }
    let one = mesh.next_step(id).expect("a route");
    let two = mesh.route(id).expect("a route").next;
    assert!(matches!(one, Next::Corner { .. }), "{one:?}");
    assert_eq!(one, two);
    // A second route on the same character replaces the first.
    let other = Vector3::new(n(8), Number::ZERO, n(26));
    mesh.set_route(id, RouteRequest::to(other, ratio(1, 2)));
    assert_eq!(mesh.state().routed().count(), 1);
    let view = mesh.route(id).expect("a route");
    assert_eq!(view.request.goal, other);
    assert_eq!(view.next, Next::Searching);
    for _ in 0..2 {
        mesh.route_pass(&|_| Some(foot), 100_000, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
    }
    let next = mesh.next_step(id).expect("a route");
    assert!(matches!(next, Next::Corner { .. }), "{next:?}");
    // The path held now ends at the second goal.
    let held = mesh.route(id).expect("a route").corners_left;
    let end = held.last().copied().expect("corners left");
    assert!(
        (end.x - other.x).abs() < n(1) && (end.z - other.z).abs() < n(1),
        "{held:?}"
    );
}
