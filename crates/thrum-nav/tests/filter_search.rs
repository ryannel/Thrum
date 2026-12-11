//! WP7.4: the search that uses the coarse graph under a query filter, and
//! the keyed random reachable point.

use std::collections::BTreeSet;

use thrum_core::profile::Number;
use thrum_nav::{NavFilter, NavLevel, NavMesh, PathOutcome, TileBuilder};
use thrum_sim3d::Vector3;

use thrum_nav_fixtures::{
    levels::{n, walker},
    routes::{
        FAR_AREA, REFUSED_AREA, ROAD_AREA, area_agent, filter_lake, lake_ends, room_and_square,
    },
};

const LIMIT: usize = 1_000_000;

fn bits(v: Vector3) -> [u32; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

#[test]
fn the_coarse_search_matches_the_plain_one_under_each_filter_and_visits_fewer() {
    let (level, water, far) = filter_lake();
    let far = [far];
    let nav = NavLevel::new(&level)
        .with_nav_boxes(&water)
        .with_area_boxes(&far);
    let mesh = NavMesh::build_whole(nav, area_agent(), &mut TileBuilder::default());
    assert!(mesh.tiles().count() >= 9, "{} tiles", mesh.tiles().count());
    let (start, goal) = lake_ends();
    let filters = [
        ("default", NavFilter::new()),
        ("road", NavFilter::new().cost(ROAD_AREA, Number::ONE / n(4))),
        ("far refused", NavFilter::new().refuse(FAR_AREA)),
    ];
    for (name, filter) in filters {
        let plain = mesh
            .path_filtered(start, goal, LIMIT, &filter)
            .expect("a start");
        let coarse = mesh
            .long_path_filtered(start, goal, LIMIT, &filter)
            .expect("a start");
        assert!(plain.is_complete() && coarse.is_complete(), "{name}");
        assert!(coarse.coarse > 0, "{name}: the coarse graph was not used");
        let (a, b) = (plain.cost, coarse.cost);
        assert!(
            (a - b).abs() <= a / n(100_000),
            "{name}: cost {a:?} against {b:?}"
        );
        assert!(
            coarse.visited < plain.visited,
            "{name}: visited {} against {}",
            coarse.visited,
            plain.visited
        );
        if name == "far refused" {
            for poly in &coarse.corridor {
                let tile = mesh.tile(poly.tile).expect("usable");
                assert_ne!(
                    tile.polygons[usize::from(poly.poly)].area,
                    FAR_AREA,
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn random_points_keep_out_of_the_room_and_the_refused_square() {
    let (level, square) = room_and_square();
    let squares = [square];
    let mesh = NavMesh::build_whole(
        NavLevel::new(&level).with_area_boxes(&squares),
        walker(),
        &mut TileBuilder::default(),
    );
    let filter = NavFilter::new().refuse(REFUSED_AREA);
    let place = Vector3::new(n(11), Number::ZERO, n(11));
    let radius = n(10);
    let mut distinct = BTreeSet::new();
    for key in 0..64u64 {
        let point = mesh
            .random_point(place, radius, &filter, key)
            .expect("a point");
        let again = mesh
            .random_point(place, radius, &filter, key)
            .expect("a point");
        assert_eq!(bits(point.at), bits(again.at), "key {key}");
        let (dx, dz) = (point.at.x - place.x, point.at.z - place.z);
        assert!(
            dx * dx + dz * dz <= radius * radius,
            "key {key}: {:?}",
            point.at
        );
        let room = point.at.x > n(2) && point.at.x < n(8) && point.at.z > n(2) && point.at.z < n(8);
        let refused =
            point.at.x > n(14) && point.at.x < n(20) && point.at.z > n(14) && point.at.z < n(20);
        assert!(!room, "key {key} in the room: {:?}", point.at);
        assert!(!refused, "key {key} in the refused square: {:?}", point.at);
        assert_ne!(point.area, REFUSED_AREA);
        let found = mesh.nearest_point(point.at).expect("on the mesh");
        assert_eq!(found.poly, point.poly, "key {key}");
        assert!(
            mesh.reachable_filtered(place, point.at, &filter),
            "key {key}"
        );
        let path = mesh
            .path_filtered(place, point.at, LIMIT, &filter)
            .expect("a path");
        assert_eq!(path.outcome, PathOutcome::Complete, "key {key}");
        distinct.insert(bits(point.at));
    }
    assert!(distinct.len() >= 16, "{} distinct points", distinct.len());
    assert_eq!(
        mesh.random_point(
            Vector3::new(n(500), Number::ZERO, n(500)),
            radius,
            &filter,
            1
        ),
        None
    );
}
