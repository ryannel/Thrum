//! WP7.3: nav areas from an area box and a mapped layer, and the query filter
//! that costs and refuses them over one mesh.

use std::collections::BTreeMap;

use thrum_core::profile::Number;
use thrum_nav::{AreaBox, NavFilter, NavLevel, NavMesh, NavPath, TileBuilder};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio},
    routes::{ROAD_AREA, STRIP_AREA, area_agent, area_ends, area_ground, area_points, strip_box},
};

const LIMIT: usize = 100_000;

fn mesh(level: &FixedLevel, boxes: &[AreaBox]) -> NavMesh {
    NavMesh::build_whole(
        NavLevel::new(level).with_area_boxes(boxes),
        area_agent(),
        &mut TileBuilder::default(),
    )
}

fn bytes(mesh: &NavMesh) -> BTreeMap<[i32; 2], Vec<u8>> {
    mesh.tiles().map(|t| (t.coord, t.to_bytes())).collect()
}

/// Whether any stretch of the path passes over the box on the ground.
fn crosses(path: &NavPath, min: Vector3, max: Vector3) -> bool {
    path.corners.windows(2).any(|pair| {
        (0..=32).any(|i| {
            let p = pair[0] + (pair[1] - pair[0]) * (n(i) / n(32));
            p.x > min.x && p.x < max.x && p.z > min.z && p.z < max.z
        })
    })
}

fn strip_crossed(path: &NavPath) -> bool {
    let strip = strip_box();
    crosses(path, strip.min, strip.max)
}

#[test]
fn polygons_take_the_area_of_the_box_the_road_and_plain_ground() {
    let level = area_ground(false);
    let strip = strip_box();
    let mesh = mesh(&level, &[strip]);
    let cell = mesh.agent().cell_size();
    let (mut strip_polys, mut road_polys) = (0, 0);
    for tile in mesh.tiles() {
        for (index, polygon) in tile.polygons.iter().enumerate() {
            let poly = thrum_nav::PolyRef {
                tile: tile.coord,
                poly: u16::try_from(index).expect("few polygons"),
            };
            let corners = mesh.polygon(poly).expect("a usable polygon");
            let within = |grow: Number| {
                corners.iter().all(|c| {
                    c.x >= strip.min.x - grow
                        && c.x <= strip.max.x + grow
                        && c.z >= strip.min.z - grow
                        && c.z <= strip.max.z + grow
                })
            };
            let on_road = corners.iter().all(|c| c.y > ratio(1, 40));
            match polygon.area {
                STRIP_AREA => {
                    strip_polys += 1;
                    assert!(
                        within(cell),
                        "a strip polygon reaches beyond the box: {corners:?}"
                    );
                }
                ROAD_AREA => {
                    road_polys += 1;
                    assert!(on_road, "a road polygon off the road: {corners:?}");
                }
                0 => {
                    let inside = corners.iter().all(|c| {
                        c.x > strip.min.x + cell
                            && c.x < strip.max.x - cell
                            && c.z > strip.min.z + cell
                            && c.z < strip.max.z - cell
                    });
                    assert!(!inside, "a plain polygon inside the box: {corners:?}");
                    assert!(!on_road, "a plain polygon on the road: {corners:?}");
                }
                other => panic!("a polygon of area {other}"),
            }
            assert_eq!(polygon.gate, None);
        }
    }
    assert!(
        strip_polys > 0 && road_polys > 0,
        "{strip_polys} {road_polys}"
    );
    // The strip's own ground, a cell in from its edge, is the strip's.
    for (name, point) in area_points() {
        let found = mesh.nearest_point(point);
        match name {
            "strip" => assert_eq!(found.map(|p| p.area), Some(STRIP_AREA)),
            "road" => assert_eq!(found.map(|p| p.area), Some(ROAD_AREA)),
            "plain" => assert_eq!(found.map(|p| p.area), Some(0)),
            _ => assert_eq!(found, None),
        }
    }
}

#[test]
fn the_area_box_changes_exactly_the_tiles_its_padded_bounds_reach() {
    let level = area_ground(false);
    let strip = strip_box();
    let without = mesh(&level, &[]);
    let with = mesh(&level, &[strip]);
    let (before, after) = (bytes(&without), bytes(&with));
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    let mut changed = 0;
    for (coord, old) in &before {
        let ([lx, lz], [hx, hz]) = with.agent().padded_bounds(*coord);
        let reaches =
            strip.min.x <= hx && strip.max.x >= lx && strip.min.z <= hz && strip.max.z >= lz;
        assert_eq!(&after[coord] != old, reaches, "tile {coord:?}");
        let mut a = NavMesh::new(area_agent());
        let mut b = NavMesh::new(area_agent());
        let id_without = a.price(NavLevel::new(&level), *coord).identity;
        let id_with = b
            .price(NavLevel::new(&level).with_area_boxes(&[strip]), *coord)
            .identity;
        assert_eq!(id_with != id_without, reaches, "identity of {coord:?}");
        changed += usize::from(reaches);
    }
    assert!(changed > 1, "{changed}");
}

#[test]
fn the_filter_costs_and_refuses_the_strip_over_one_mesh() {
    let strip = strip_box();
    let level = area_ground(false);
    let mesh = mesh(&level, &[strip]);
    let (start, goal) = area_ends();
    let ask = |filter: &NavFilter| {
        let path = mesh
            .path_filtered(start, goal, LIMIT, filter)
            .expect("a start on the mesh");
        assert!(path.is_complete(), "{path:?}");
        path
    };
    assert!(
        strip_crossed(&ask(&NavFilter::new())),
        "the default filter goes round"
    );
    let dear = ask(&NavFilter::new().cost(STRIP_AREA, n(4)));
    assert!(
        !strip_crossed(&dear),
        "a dear strip is crossed: {:?}",
        dear.corners
    );
    let cheap = ask(&NavFilter::new().cost(STRIP_AREA, ratio(3, 2)));
    assert!(
        strip_crossed(&cheap),
        "a cheap strip is not crossed: {:?}",
        cheap.corners
    );
    let refused = ask(&NavFilter::new().refuse(STRIP_AREA));
    assert!(!strip_crossed(&refused), "a refused strip is crossed");
    // A straight walk across the strip is refused under that filter alone.
    let (west, east) = (
        Vector3::new(n(14), Number::ZERO, n(12)),
        Vector3::new(n(34), Number::ZERO, n(12)),
    );
    assert!(mesh.straight_walk(west, east));
    assert!(!mesh.straight_walk_filtered(west, east, &NavFilter::new().refuse(STRIP_AREA)));
    // The nearest point does not take the filter: asked from on the strip,
    // it is on the strip.
    let on = mesh
        .nearest_point(Vector3::new(n(24), Number::ZERO, n(12)))
        .expect("the strip is mesh");
    assert_eq!(on.area, STRIP_AREA);
    // With the ways round walled off, the refused strip leaves no way.
    let walled = area_ground(true);
    let shut = self::mesh(&walled, &[strip]);
    let refuse = NavFilter::new().refuse(STRIP_AREA);
    assert!(shut.reachable(start, goal));
    assert!(!shut.reachable_filtered(start, goal, &refuse));
    let none = shut
        .path_filtered(start, goal, LIMIT, &refuse)
        .expect("a start on the mesh");
    assert_eq!(none.outcome, thrum_nav::PathOutcome::NoWay, "{none:?}");
}

#[test]
fn a_cheap_road_draws_the_path_along_it() {
    let level = area_ground(false);
    let mesh = mesh(&level, &[strip_box()]);
    let (start, goal) = area_ends();
    let on_road = |path: &NavPath| {
        path.corners
            .windows(2)
            .filter(|pair| pair[0].y > ratio(1, 40) && pair[1].y > ratio(1, 40))
            .map(|pair| (pair[1] - pair[0]).length())
            .fold(Number::ZERO, |sum, length| sum + length)
    };
    let plain = mesh
        .path_filtered(start, goal, LIMIT, &NavFilter::new())
        .expect("a path");
    let road = mesh
        .path_filtered(
            start,
            goal,
            LIMIT,
            &NavFilter::new().cost(ROAD_AREA, ratio(1, 10)),
        )
        .expect("a path");
    assert!(plain.is_complete() && road.is_complete());
    assert_eq!(on_road(&plain), Number::ZERO, "{:?}", plain.corners);
    assert!(on_road(&road) > n(20), "{:?}", road.corners);
}

#[test]
fn more_filters_build_no_more_tiles() {
    let level = area_ground(false);
    let strip = [strip_box()];
    let nav = NavLevel::new(&level).with_area_boxes(&strip);
    let (start, goal) = area_ends();
    let built = |filters: &[NavFilter]| {
        let mut mesh = NavMesh::new(area_agent());
        mesh.want(thrum_nav::level_tiles(nav, mesh.agent()));
        mesh.build_pending(nav, &mut TileBuilder::default());
        for filter in filters {
            mesh.path_filtered(start, goal, LIMIT, filter);
        }
        (mesh.tiles().count(), mesh.ready_totals())
    };
    let one = built(&[NavFilter::new()]);
    let four = built(&[
        NavFilter::new(),
        NavFilter::new().cost(STRIP_AREA, n(4)),
        NavFilter::new().refuse(STRIP_AREA),
        NavFilter::new().cost(ROAD_AREA, ratio(1, 10)),
    ]);
    assert_eq!(one, four);
}
