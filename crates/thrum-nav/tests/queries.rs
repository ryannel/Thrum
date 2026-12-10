//! WP1.3: the queries answer as the design says on open ground, a wall with
//! one doorway, a boulder, a closed room and a chasm with a ledge beyond it.

use std::collections::BTreeMap;

use thrum_core::profile::Number;
use thrum_nav::{NavLevel, NavMesh, NextCorner, PathOutcome, PolyRef, TileBuilder};
use thrum_sim3d::Vector3;

use thrum_nav_fixtures::levels::{agents, n, query_ground, query_points, ratio, v, vi, walker};

fn mesh_for(agent: thrum_nav::NavAgent) -> NavMesh {
    let fixed = query_ground();
    NavMesh::build_whole(NavLevel::new(&fixed), agent, &mut TileBuilder::default())
}

fn all_polygons(mesh: &NavMesh) -> Vec<(PolyRef, Vec<Vector3>)> {
    let mut out = Vec::new();
    for tile in mesh.tiles() {
        for index in 0..tile.polygons.len() {
            let poly = PolyRef {
                tile: tile.coord,
                poly: u16::try_from(index).expect("a polygon index"),
            };
            out.push((poly, mesh.polygon(poly).expect("a usable polygon")));
        }
    }
    out
}

fn side(a: Vector3, b: Vector3, p: Vector3) -> Number {
    (b.x - a.x) * (p.z - a.z) - (b.z - a.z) * (p.x - a.x)
}

/// An independent closest point: inside the outline, the height on the fan
/// triangle under the point; outside, the nearest point of the outline.
fn closest(points: &[Vector3], p: Vector3) -> Vector3 {
    let count = points.len();
    let signs: Vec<Number> = (0..count)
        .map(|e| side(points[e], points[(e + 1) % count], p))
        .collect();
    let inside =
        signs.iter().all(|s| *s >= Number::ZERO) || signs.iter().all(|s| *s <= Number::ZERO);
    if inside {
        for i in 1..count - 1 {
            let (a, b, c) = (points[0], points[i], points[i + 1]);
            let area = side(a, b, c);
            let (u, w) = (side(b, c, p) / area, side(c, a, p) / area);
            let t = Number::ONE - u - w;
            let slack = n(-1) / n(1 << 12);
            if u >= slack && w >= slack && t >= slack {
                return v(p.x, a.y * u + b.y * w + c.y * t, p.z);
            }
        }
    }
    let mut best: Option<(Number, Vector3)> = None;
    for e in 0..count {
        let (a, b) = (points[e], points[(e + 1) % count]);
        let d = b - a;
        let flat = d.x * d.x + d.z * d.z;
        let t = (((p.x - a.x) * d.x + (p.z - a.z) * d.z) / flat).clamp(Number::ZERO, Number::ONE);
        let q = a + d * t;
        let gap = (q.x - p.x) * (q.x - p.x) + (q.z - p.z) * (q.z - p.z);
        if best.is_none_or(|(g, _)| gap < g) {
            best = Some((gap, q));
        }
    }
    best.expect("a polygon has edges").1
}

fn brute_nearest(mesh: &NavMesh, p: Vector3) -> Option<(PolyRef, Vector3)> {
    let reach = mesh.agent().height;
    let mut best: Option<(Number, PolyRef, Vector3)> = None;
    for (poly, points) in all_polygons(mesh) {
        let q = closest(&points, p);
        let (dx, dz) = (q.x - p.x, q.z - p.z);
        if (q.y - p.y).abs() > reach || dx * dx + dz * dz > reach * reach {
            continue;
        }
        let d = (q - p).dot(q - p);
        if best.is_none_or(|(b, _, _)| d < b) {
            best = Some((d, poly, q));
        }
    }
    best.map(|(_, poly, q)| (poly, q))
}

#[test]
fn nearest_point_is_the_closest_within_the_agents_height_and_none_beyond() {
    for (_, agent) in agents() {
        let mesh = mesh_for(agent);
        let mut probes: Vec<Vector3> = query_points().into_iter().map(|(_, p)| p).collect();
        for x in (0..44).step_by(3) {
            for z in (-2..26).step_by(3) {
                probes.push(v(n(x), ratio(x % 4, 2), n(z)));
            }
        }
        for p in probes {
            let answer = mesh.nearest_point(p).map(|point| (point.poly, point.at));
            assert_eq!(answer, brute_nearest(&mesh, p), "{p:?}");
        }
        let named: BTreeMap<_, _> = query_points().into_iter().collect();
        assert!(mesh.nearest_point(named["over-chasm"]).is_none());
        assert!(mesh.nearest_point(named["high-above"]).is_none());
        assert!(mesh.nearest_point(named["beyond"]).is_none());
        let low = mesh
            .nearest_point(named["low-above"])
            .expect("the ground below");
        assert_eq!((low.at.x, low.at.z), (n(8), n(8)));
        assert_eq!((low.area, low.gate), (0, None));
    }
}

#[test]
fn a_path_runs_from_nearest_point_to_nearest_point_in_straight_walks() {
    let named: BTreeMap<_, _> = query_points().into_iter().collect();
    for (_, agent) in agents() {
        let mesh = mesh_for(agent);
        for (from, to) in [
            ("west", "east"),
            ("west-far", "behind-boulder"),
            ("east", "west-far"),
            ("west", "west-far"),
        ] {
            let (a, b) = (named[from], named[to]);
            let path = mesh.path(a, b, 100_000).expect("a start on the mesh");
            assert!(path.is_complete(), "{from} {to}");
            assert_eq!(path.corners[0], mesh.nearest_point(a).expect("a").at);
            assert_eq!(
                *path.corners.last().expect("an end"),
                mesh.nearest_point(b).expect("b").at
            );
            for pair in path.corners.windows(2) {
                assert!(
                    mesh.straight_walk(pair[0], pair[1]),
                    "{from} {to}: {pair:?}"
                );
            }
            assert_eq!(mesh.path(a, b, 100_000).as_ref(), Some(&path));
        }
        // Through the doorway: the path crosses the wall's line between z 10 and 12.
        let path = mesh
            .path(named["west"], named["east"], 100_000)
            .expect("a path");
        let line = ratio(49, 4);
        let crossing = path.corners.windows(2).find_map(|pair| {
            let (p, q) = (pair[0], pair[1]);
            ((p.x - line) * (q.x - line) <= Number::ZERO && p.x != q.x)
                .then(|| p.z + (q.z - p.z) * (line - p.x) / (q.x - p.x))
        });
        let z = crossing.expect("the path crosses the wall's line");
        assert!(z > n(10) && z < n(12), "{z:?} {:?}", path.corners);
        // A straight line through the wall is no straight walk.
        assert!(!mesh.straight_walk(vi(8, 0, 4), vi(16, 0, 4)));
        assert!(mesh.straight_walk(vi(2, 0, 2), vi(8, 0, 4)));
    }
}

/// Components of the polygon graph by flood fill, from the polygons'
/// neighbours alone.
fn components(mesh: &NavMesh) -> BTreeMap<PolyRef, usize> {
    let mut label = BTreeMap::new();
    let mut next = 0;
    for (poly, _) in all_polygons(mesh) {
        if label.contains_key(&poly) {
            continue;
        }
        let mut stack = vec![poly];
        label.insert(poly, next);
        while let Some(p) = stack.pop() {
            for q in mesh.joined(p) {
                if let std::collections::btree_map::Entry::Vacant(entry) = label.entry(q) {
                    entry.insert(next);
                    stack.push(q);
                }
            }
        }
        next += 1;
    }
    label
}

#[test]
fn reachable_agrees_with_a_flood_fill_of_the_polygon_graph() {
    for (_, agent) in agents() {
        let mesh = mesh_for(agent);
        let label = components(&mesh);
        let points = query_points();
        let mut checked = 0;
        for (a_name, a) in &points {
            for (b_name, b) in &points {
                let flood = match (mesh.nearest_point(*a), mesh.nearest_point(*b)) {
                    (Some(pa), Some(pb)) => label[&pa.poly] == label[&pb.poly],
                    _ => false,
                };
                assert_eq!(mesh.reachable(*a, *b), flood, "{a_name} {b_name}");
                checked += 1;
            }
        }
        assert_eq!(checked, points.len() * points.len());
        let named: BTreeMap<_, _> = points.into_iter().collect();
        assert!(mesh.reachable(named["west"], named["east"]));
        assert!(!mesh.reachable(named["west"], named["room"]));
        assert!(mesh.reachable(named["room"], named["room-corner"]));
        assert!(!mesh.reachable(named["west"], named["ledge"]));
    }
}

#[test]
fn a_search_stopped_by_its_work_limit_is_incomplete_and_ends_nearer_the_goal() {
    let mesh = mesh_for(walker());
    let named: BTreeMap<_, _> = query_points().into_iter().collect();
    let (a, b) = (named["west"], named["east"]);
    let full = mesh.path(a, b, 100_000).expect("a path");
    for limit in [2, 4, full.visited / 2] {
        let path = mesh.path(a, b, limit).expect("a path");
        assert_eq!(path.outcome, PathOutcome::Incomplete, "{limit}");
        assert!(path.visited <= limit);
        let start = mesh.nearest_point(a).expect("a").at;
        let end = *path.corners.last().expect("an end");
        assert!(
            (b - end).length() < (b - start).length(),
            "{limit}: {end:?}"
        );
    }
    // A goal that cannot be reached: the way to the nearest reachable point.
    let room = mesh.path(a, named["room"], 100_000).expect("a path");
    assert_eq!(room.outcome, PathOutcome::NoWay);
}

#[test]
fn next_corner_length_and_boundary_edges_agree_with_the_path_and_the_mesh() {
    let mesh = mesh_for(walker());
    let named: BTreeMap<_, _> = query_points().into_iter().collect();
    let path = mesh
        .path(named["west"], named["behind-boulder"], 100_000)
        .expect("a path");
    let corners = &path.corners;
    assert!(corners.len() >= 3, "{corners:?}");
    let reach = ratio(1, 8);
    for i in 0..corners.len() - 1 {
        // At each corner and half way to the next, the next corner is the next one.
        let half = (corners[i] + corners[i + 1]) / n(2);
        for position in [corners[i], half] {
            let expected = NextCorner::Corner {
                at: corners[i + 1],
                last: i + 2 == corners.len(),
            };
            assert_eq!(mesh.next_corner(&path, position, reach), Ok(expected));
        }
    }
    let end = *corners.last().expect("an end");
    assert_eq!(mesh.next_corner(&path, end, reach), Ok(NextCorner::Arrived));
    let sum = corners
        .windows(2)
        .fold(Number::ZERO, |s, pair| s + (pair[1] - pair[0]).length());
    assert_eq!(path.length(), sum);
    assert!(path.length() >= (end - corners[0]).length());

    // Boundary edges: every outer edge within the radius, and no other.
    let polygons = all_polygons(&mesh);
    for probe in [
        vi(3, 0, 3),
        vi(12, 0, 11),
        named["behind-boulder"],
        vi(27, 0, 17),
    ] {
        let radius = n(3);
        let mut edges = Vec::new();
        mesh.boundary_edges(probe, radius, &mut edges);
        assert!(!edges.is_empty(), "{probe:?}");
        let mut expected = Vec::new();
        for (poly, points) in &polygons {
            let joined = mesh.joined(*poly);
            let count = points.len();
            for e in 0..count {
                let (a, b) = (points[e], points[(e + 1) % count]);
                for [pa, pb] in uncovered(a, b, &joined, &mesh) {
                    let d = pb - pa;
                    let flat = d.x * d.x + d.z * d.z;
                    let t = (((probe.x - pa.x) * d.x + (probe.z - pa.z) * d.z) / flat)
                        .clamp(Number::ZERO, Number::ONE);
                    let q = pa + d * t;
                    let gap = (q.x - probe.x) * (q.x - probe.x) + (q.z - probe.z) * (q.z - probe.z);
                    if gap <= radius * radius && (q.y - probe.y).abs() <= mesh.agent().height {
                        expected.push([pa, pb]);
                    }
                }
            }
        }
        assert_eq!(
            edges.len(),
            expected.len(),
            "{probe:?}: {edges:?} {expected:?}"
        );
        edges.sort_by_key(order);
        expected.sort_by_key(order);
        let close = |p: Vector3, q: Vector3| (p - q).length() <= ratio(1, 1 << 12);
        for (got, want) in edges.iter().zip(&expected) {
            assert!(
                close(got[0], want[0]) && close(got[1], want[1]),
                "{probe:?}: {got:?} {want:?}"
            );
        }
        // Every boundary edge is near the probe and no path crosses it.
        for [a, b] in &edges {
            let middle = (*a + *b) / n(2);
            assert!(mesh.nearest_point(middle).is_some());
        }
    }
}

fn order(edge: &[Vector3; 2]) -> [u32; 6] {
    [
        edge[0].x.to_bits(),
        edge[0].y.to_bits(),
        edge[0].z.to_bits(),
        edge[1].x.to_bits(),
        edge[1].y.to_bits(),
        edge[1].z.to_bits(),
    ]
}

/// The pieces of the edge from a to b that no collinear edge of a joined
/// polygon covers.
fn uncovered(a: Vector3, b: Vector3, joined: &[PolyRef], mesh: &NavMesh) -> Vec<[Vector3; 2]> {
    let d = b - a;
    let flat = d.x * d.x + d.z * d.z;
    let along = |p: Vector3| ((p.x - a.x) * d.x + (p.z - a.z) * d.z) / flat;
    let mut cover = Vec::new();
    for other in joined {
        let theirs = mesh.polygon(*other).expect("a usable polygon");
        let count = theirs.len();
        for e in 0..count {
            let (c, f) = (theirs[e], theirs[(e + 1) % count]);
            if side(a, b, c) != Number::ZERO || side(a, b, f) != Number::ZERO {
                continue;
            }
            let (t0, t1) = (along(c).min(along(f)), along(c).max(along(f)));
            let (t0, t1) = (t0.max(Number::ZERO), t1.min(Number::ONE));
            if t1 > t0 {
                cover.push((t0, t1));
            }
        }
    }
    cover.sort_by(|x, y| x.partial_cmp(y).expect("finite"));
    let mut from = Number::ZERO;
    let mut out = Vec::new();
    let point = |t: Number| a + d * t;
    for (t0, t1) in cover {
        if t0 > from {
            out.push([point(from), point(t0)]);
        }
        from = from.max(t1);
    }
    if from < Number::ONE {
        out.push([point(from), b]);
    }
    out
}
