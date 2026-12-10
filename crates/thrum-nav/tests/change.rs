//! WP1.4: a nav gate closing and opening rebuilds exactly the tiles its
//! bounds reach, and paths go round it meanwhile and after.

use thrum_core::profile::Number;
use thrum_nav::{NavLevel, NavMesh, NavPath, TileBuilder, level_tiles};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::levels::{gate_box, gate_ground, n, vi, walker};

fn mesh_of(level: &FixedLevel) -> NavMesh {
    NavMesh::build_whole(NavLevel::new(level), walker(), &mut TileBuilder::default())
}

/// Tiles whose padded bounds the box reaches, found from the agent alone.
fn reached(mesh: &NavMesh, min: Vector3, max: Vector3) -> Vec<[i32; 2]> {
    mesh.tiles()
        .map(|tile| tile.coord)
        .filter(|&coord| {
            let ([lx, lz], [hx, hz]) = mesh.agent().padded_bounds(coord);
            min.x <= hx && max.x >= lx && min.z <= hz && max.z >= lz
        })
        .collect()
}

fn west() -> Vector3 {
    vi(4, 0, 6)
}

fn east() -> Vector3 {
    vi(28, 0, 6)
}

/// Flat distance from a point to a box.
fn to_box(p: Vector3, min: Vector3, max: Vector3) -> Number {
    let dx = (min.x - p.x).max(p.x - max.x).max(Number::ZERO);
    let dz = (min.z - p.z).max(p.z - max.z).max(Number::ZERO);
    (dx * dx + dz * dz).sqrt()
}

/// Where the path crosses x, if it does.
fn crossing(path: &NavPath, x: Number) -> Vec<Number> {
    path.corners
        .windows(2)
        .filter_map(|pair| {
            let (p, q) = (pair[0], pair[1]);
            ((p.x - x) * (q.x - x) <= Number::ZERO && p.x != q.x)
                .then(|| p.z + (q.z - p.z) * (x - p.x) / (q.x - p.x))
        })
        .collect()
}

fn goes_round(mesh: &NavMesh, which: usize) {
    let (min, max) = gate_box(which);
    let path = mesh
        .path(west(), east(), 100_000)
        .expect("a start on the mesh");
    assert!(path.is_complete(), "{path:?}");
    let middle = (min.x + max.x) / n(2);
    for z in crossing(&path, middle) {
        assert!(z > n(20), "crosses the gate's wall at {z:?}");
    }
    let clearance = mesh.agent().radius - mesh.agent().cell_size();
    for corner in &path.corners {
        assert!(to_box(*corner, min, max) >= clearance, "{corner:?}");
    }
    for pair in path.corners.windows(2) {
        assert!(mesh.straight_walk(pair[0], pair[1]));
    }
}

fn close_and_open(which: usize, expected: &[[i32; 2]]) {
    let open = gate_ground(false, false);
    let closed = gate_ground(which == 0, which == 1);
    let mut mesh = mesh_of(&open);
    let first = mesh_of(&open);
    let (min, max) = gate_box(which);

    // A path held before the gate closes; it uses the doorway.
    let held = mesh.path(west(), east(), 100_000).expect("a path");
    let middle = (min.x + max.x) / n(2);
    assert!(
        crossing(&held, middle)
            .iter()
            .any(|z| *z > n(10) && *z < n(12))
    );
    // A path that crosses no changed tile.
    let near = mesh
        .path(vi(2, 0, 2), vi(6, 0, 4), 100_000)
        .expect("a path");

    let reach = reached(&mesh, min, max);
    let before: Vec<_> = reach
        .iter()
        .map(|&c| mesh.generation(c).expect("known"))
        .collect();
    let changed = mesh.level_changed(min, max);
    assert_eq!(changed, expected);
    assert_eq!(changed, reach);
    for (coord, old) in changed.iter().zip(before) {
        assert_eq!(mesh.generation(*coord), Some(old + 1));
        assert!(mesh.tile(*coord).is_none(), "{coord:?} is still usable");
    }
    assert_eq!(&mesh.pending()[..changed.len()], &changed[..]);

    // While the tiles wait: the held path is stale, the other is not, and no
    // new path crosses a waiting tile.
    assert!(
        mesh.next_corner(&held, held.corners[0], Number::ZERO)
            .is_err()
    );
    assert!(
        mesh.next_corner(&near, near.corners[0], Number::ZERO)
            .is_ok()
    );
    let waiting = mesh.path(west(), east(), 100_000).expect("a path");
    assert!(waiting.corridor.iter().all(|p| !changed.contains(&p.tile)));
    assert!(
        waiting.is_complete(),
        "the way round by z 20 to 24 is built"
    );
    for z in crossing(&waiting, middle) {
        assert!(z > n(20), "{z:?}");
    }

    // Rebuilt tiles equal a fresh build of the changed level.
    let rebuilt = mesh.build_pending(NavLevel::new(&closed), &mut TileBuilder::default());
    assert_eq!(rebuilt, reach.len());
    let fresh = mesh_of(&closed);
    assert!(mesh.tiles().eq(fresh.tiles()));
    goes_round(&mesh, which);

    // Opening restores the first mesh.
    let reopened = mesh.level_changed(min, max);
    assert_eq!(reopened, changed);
    mesh.build_pending(NavLevel::new(&open), &mut TileBuilder::default());
    assert!(mesh.tiles().eq(first.tiles()));
    let again = mesh.path(west(), east(), 100_000).expect("a path");
    assert_eq!(again.corners, held.corners);
}

#[test]
fn a_gate_in_the_middle_of_a_tile_changes_that_tile_alone() {
    close_and_open(0, &[[1, 1]]);
}

#[test]
fn a_gate_a_fifth_of_the_radius_inside_a_tile_edge_changes_it_and_its_neighbour() {
    close_and_open(1, &[[1, 1], [2, 1]]);
}

#[test]
fn the_tiles_of_a_level_cover_the_gates() {
    let fixed = gate_ground(true, true);
    let tiles = level_tiles(NavLevel::new(&fixed), &walker());
    assert!(tiles.contains(&[1, 1]) && tiles.contains(&[2, 1]));
}
