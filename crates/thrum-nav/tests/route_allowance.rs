//! Count dispatch independently of the pass, including the last batch of a tick.
use thrum_core::StableId;
use thrum_nav::{NavLevel, NavMesh, Next, PathOutcome, RoutePassReport, RouteRequest, TileBuilder};
use thrum_nav_fixtures::{
    levels::{lake, n, ratio, v, walker},
    routes::route_ground,
};
use thrum_sim3d::Vector3;

use crate::route_pass::ends;

fn ground() -> NavMesh {
    NavMesh::build_whole(
        NavLevel::new(&route_ground()),
        walker(),
        &mut TileBuilder::default(),
    )
}

type Trip = (Vector3, Vector3);
type Tick = (RoutePassReport, Vec<Next>, usize);

fn run(
    mut mesh: NavMesh,
    trips: &[Trip],
    limit: u32,
    allowance: usize,
    ticks: usize,
    many: bool,
    expected: PathOutcome,
) -> Vec<Tick> {
    let executor = crate::support::executor(many);
    let ids: Vec<_> = (0..trips.len()).map(|i| StableId(i as u128 + 1)).collect();
    for (&id, &(_, goal)) in ids.iter().zip(trips) {
        mesh.set_route(
            id,
            RouteRequest::to(goal, ratio(1, 4)).with_search_limit(limit),
        );
    }
    let place = |id: StableId| Some(trips[id.0 as usize - 1].0);
    let zero = mesh.route_pass(&place, 0, |_, _| panic!("zero allowance dispatched work"));
    assert_eq!((zero.run, zero.served, zero.waiting), (0, 0, trips.len()));
    let mut trace = Vec::new();
    for _ in 0..ticks {
        let mut dispatched = Vec::new();
        let mut grouped = 0;
        let report = mesh.route_pass(&place, allowance as u64, |jobs, search| {
            dispatched.extend(jobs.iter().map(|j| j.id));
            if jobs.len() >= 8 {
                grouped += jobs.len();
            }
            executor.for_each_mut(jobs, search);
        });
        assert_eq!(dispatched, report.served_routes);
        assert_eq!(
            (report.run, report.served),
            (dispatched.len(), dispatched.len())
        );
        let steps = ids
            .iter()
            .map(|&id| mesh.next_step(id).expect("route"))
            .collect();
        trace.push((report, steps, grouped));
    }
    for id in ids {
        assert_eq!(mesh.route(id).expect("route").outcome, Some(expected));
    }
    trace
}

#[test]
fn searches_that_hit_the_limit() {
    let trips = [(v(n(2), n(0), n(3)), v(n(16), n(0), n(3))); 64];
    let trace = run(ground(), &trips, 2, 4, 32, false, PathOutcome::Incomplete);
    assert_eq!(trace.iter().map(|t| t.0.served).sum::<usize>(), 64);
    for (r, _, _) in trace {
        assert_eq!(r.visited, 2 * r.served);
        assert_eq!(r.coarse, 0);
        assert!(r.visited <= 6);
    }
}

#[test]
fn lone_search_keeps_its_limit() {
    let mesh = ground();
    let (a, b) = ends(0);
    let path = mesh.long_path(a, b, 4096).expect("path");
    let allowance = path.visited.div_ceil(2);
    let trace = run(
        mesh,
        &[(a, b)],
        u32::try_from(16 * allowance).expect("small level"),
        allowance,
        2,
        false,
        PathOutcome::Complete,
    );
    let r = &trace[0].0;
    assert_eq!(r.run, 1);
    assert!(r.visited > allowance);
    assert!(matches!(trace[1].1[0], Next::Corner { .. }));
    assert_eq!(r.visited, path.visited);
    assert_eq!(path.outcome, PathOutcome::Complete);
}

#[test]
fn short_searches_share_batches() {
    let trips: Vec<_> = (0..64).map(ends).collect();
    let mesh = ground();
    let allowance = 40
        * trips
            .iter()
            .map(|&(a, b)| {
                let path = mesh.long_path(a, b, 4096).expect("path");
                path.visited + path.coarse
            })
            .max()
            .expect("routes");
    let trace = run(
        mesh,
        &trips,
        4096,
        allowance,
        4,
        false,
        PathOutcome::Complete,
    );
    assert!(trace[0].2 >= 32);
    for (r, _, _) in &trace {
        assert!(r.visited + r.coarse <= allowance * 3 / 2);
    }
    assert_eq!(
        trace,
        run(
            ground(),
            &trips,
            4096,
            allowance,
            4,
            true,
            PathOutcome::Complete
        )
    );
}

#[test]
fn lake_charges_the_backward_search() {
    let (fixed, water) = lake();
    let build = || {
        NavMesh::build_whole(
            NavLevel::new(&fixed).with_nav_boxes(&water),
            walker(),
            &mut TileBuilder::default(),
        )
    };
    let (a, b) = (v(n(8), n(0), n(24)), v(n(88), n(0), n(24)));
    let mesh = build();
    let path = mesh.long_path(a, b, 4096).expect("lake path");
    let allowance = path.visited + path.coarse;
    let trips = [(a, b); 8];
    let trace = run(
        mesh,
        &trips,
        4096,
        allowance,
        9,
        false,
        PathOutcome::Complete,
    );
    let r = &trace[0].0;
    assert_eq!((r.visited, r.coarse), (path.visited, path.coarse));
    assert!(r.coarse > 0 && r.visited < allowance);
    assert_eq!((r.served, r.waiting), (1, 7));
    assert_eq!(
        trace,
        run(
            build(),
            &trips,
            4096,
            allowance,
            9,
            true,
            PathOutcome::Complete
        )
    );
}

#[test]
fn the_route_limit_covers_both_traversals() {
    let (fixed, water) = lake();
    let mut mesh = NavMesh::build_whole(
        NavLevel::new(&fixed).with_nav_boxes(&water),
        walker(),
        &mut TileBuilder::default(),
    );
    let id = StableId(1);
    let (west, east) = (v(n(8), n(0), n(24)), v(n(88), n(0), n(24)));
    for (a, b) in [(west, east), (east, west)] {
        let full = mesh.long_path(a, b, 4096).unwrap();
        let cost = full.visited + full.coarse;
        assert!(full.coarse > 2 && full.visited > 2);
        for limit in [
            0,
            1,
            2,
            6,
            full.coarse - 1,
            full.coarse,
            full.coarse + 1,
            2 * full.coarse - 1,
            2 * full.coarse,
            2 * full.coarse + 1,
            cost - 1,
            cost,
            cost + 1,
        ] {
            for allowance in [1, 4, 2 * cost] {
                mesh.clear_route(id);
                mesh.set_route(
                    id,
                    RouteRequest::to(b, ratio(1, 4))
                        .with_search_limit(u32::try_from(limit).unwrap()),
                );
                let r = mesh.route_pass(&|_| Some(a), allowance as u64, |jobs, search| {
                    jobs.iter_mut().for_each(search);
                });
                assert_eq!((r.run, r.served), (1, 1));
                assert_eq!(r.visited + r.coarse, limit.min(cost));
                assert_eq!(
                    r.coarse,
                    if limit / 2 >= full.coarse {
                        full.coarse
                    } else {
                        0
                    }
                );
                let outcome = if limit >= cost {
                    PathOutcome::Complete
                } else {
                    PathOutcome::Incomplete
                };
                assert_eq!(mesh.route(id).unwrap().outcome, Some(outcome));
            }
        }
    }
}

#[test]
fn mixed_costs_reserve_every_search_before_the_last() {
    let point = |x| v(n(x), n(0), n(3));
    let run_queue = |allowance: u64, limits: &[u32], many: bool| {
        let mut mesh = ground();
        let executor = crate::support::executor(many);
        let mut expected = Vec::new();
        for i in 0..64 {
            let id = StableId(i as u128 + 1);
            let goal = point(if i == 0 || i % 11 == 10 { 3 } else { 16 });
            let limit = limits[i % limits.len()];
            mesh.set_route(
                id,
                RouteRequest::to(goal, ratio(1, 4)).with_search_limit(limit),
            );
            let path = mesh.path(point(2), goal, limit as usize).unwrap();
            expected.push((id, path.visited, path.outcome));
        }
        let mut trace = Vec::new();
        let mut at = 0;
        while at < expected.len() {
            let mut ids = Vec::new();
            let report = mesh.route_pass(&|_| Some(point(2)), allowance, |jobs, search| {
                ids.extend(jobs.iter().map(|j| j.id));
                executor.for_each_mut(jobs, search);
            });
            assert!(report.run > 0);
            assert_eq!(ids, report.served_routes);
            assert_eq!((report.run, report.served), (ids.len(), ids.len()));
            let mut work = 0;
            for id in ids {
                assert!(work < allowance, "started after allowance was spent");
                let (want, visited, outcome) = expected[at];
                assert_eq!(id, want);
                assert_eq!(mesh.route(id).unwrap().outcome, Some(outcome));
                assert!(visited <= limits[at % limits.len()] as usize);
                work += visited as u64;
                at += 1;
            }
            assert_eq!(report.visited as u64, work);
            assert_eq!(report.coarse, 0);
            trace.push(report);
        }
        trace
    };
    for (allowance, limits) in [
        (4, &[2][..]),
        (9, &[4]),
        (16, &[8]),
        (7, &[1, 2, 32, 3, 7]),
        (2, &[8, 1, 4]),
    ] {
        assert_eq!(
            run_queue(allowance, limits, false),
            run_queue(allowance, limits, true)
        );
    }
}

#[test]
fn bounded_routes_keep_walking_across_the_lake() {
    let (fixed, water) = lake();
    let agent = walker();
    let mut mesh = NavMesh::build_whole(
        NavLevel::new(&fixed).with_nav_boxes(&water),
        agent,
        &mut TileBuilder::default(),
    );
    let id = StableId(1);
    let (west, east) = (v(n(8), n(0), n(24)), v(n(88), n(0), n(24)));
    for (start, goal) in [(west, east), (east, west)] {
        let nodes = u32::try_from(mesh.long_path(start, goal, 4096).unwrap().coarse).unwrap();
        for limit in [
            nodes,
            nodes + 1,
            nodes + 20,
            2 * nodes - 1,
            2 * nodes,
            2 * nodes + 1,
        ] {
            for allowance in [4, thrum_nav::DEFAULT_ROUTE_ALLOWANCE] {
                mesh.clear_route(id);
                mesh.set_route(
                    id,
                    RouteRequest::to(goal, ratio(1, 4)).with_search_limit(limit),
                );
                let mut foot = start;
                for tick in 0..1600 {
                    let report = mesh.route_pass(&|_| Some(foot), allowance, |jobs, search| {
                        jobs.iter_mut().for_each(search);
                    });
                    assert_eq!(report.run, report.served);
                    assert!(report.visited + report.coarse <= limit as usize);
                    match mesh.next_step(id).unwrap() {
                        Next::Arrived => break,
                        Next::Searching => {}
                        Next::Corner { at, .. } => {
                            foot = thrum_nav_fixtures::mover::step_toward(
                                &fixed,
                                &agent,
                                agent.layers,
                                foot,
                                at,
                                ratio(1, 5),
                            );
                        }
                        step => panic!("{limit} at {allowance}, tick {tick}, {foot:?}: {step:?}"),
                    }
                }
                assert_eq!(
                    mesh.next_step(id),
                    Some(Next::Arrived),
                    "{limit} at {allowance}, {foot:?}"
                );
            }
        }
    }
}
