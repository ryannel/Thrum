//! Compare incremental joins with a full derivation for each question.
use crate::route_bytes::{decode, encoded};
use thrum_core::{StableId, profile::Number};
use thrum_nav::{Demand, Interest, NavLevel, NavMesh, NoStore, RouteRequest};
use thrum_nav_fixtures::levels::{lake_with_gate, vi, walker};
use thrum_sim3d::Vector3;

fn ready(mesh: &mut NavMesh, level: NavLevel<'_>) {
    mesh.ready(level, &NoStore, |jobs, build| {
        jobs.iter_mut().for_each(build);
    });
}

fn trip(i: i32) -> (Vector3, Vector3) {
    let a = vi(8, 0, 8 + i);
    let b = vi(88, 0, 39 - i);
    if i % 2 == 0 { (a, b) } else { (b, a) }
}

fn verify(mesh: &mut NavMesh, level: NavLevel<'_>) {
    let before = mesh.coarse_edges_worked();
    assert!(mesh.tiles().count() >= 64 && before > 0);
    let mut fresh = NavMesh::new(walker());
    for i in 0..32 {
        let (a, b) = trip(i);
        let old = fresh.coarse_edges_worked();
        fresh.restore(mesh.state());
        ready(&mut fresh, level);
        assert!(fresh.coarse_edges_worked() - old > 64);
        let path = mesh.long_path(a, b, 100_000).expect("path");
        assert!(path.coarse > 0);
        assert_eq!(Some(path), fresh.long_path(a, b, 100_000));
    }
    let serve = |mesh: &mut NavMesh, many| {
        let executor = crate::support::executor(many);
        for id in 1..=64 {
            let goal = trip(i32::try_from(id % 32).expect("valid trip")).1;
            mesh.set_route(StableId(id), RouteRequest::to(goal, Number::ONE));
        }
        let report = mesh.route_pass(
            &|id| Some(trip(i32::try_from(id.0 % 32).expect("valid trip")).0),
            u64::MAX,
            |jobs, run| {
                assert_eq!(jobs.len(), 8);
                executor.for_each_mut(jobs, run);
            },
        );
        assert_eq!(report.served, 64);
        assert!(report.coarse > 0);
        (report, encoded(mesh.state()))
    };
    assert_eq!(serve(mesh, true), serve(&mut fresh, false));
    assert_eq!(before, mesh.coarse_edges_worked());
    for id in 1..=64 {
        assert!(mesh.clear_route(StableId(id)));
    }
}

#[test]
fn joins_follow_demand_rebuild_eviction_and_rewind() {
    let gate = (vi(35, -1, 2), vi(37, 2, 6));
    let (ground, water) = lake_with_gate(None);
    let (closed, _) = lake_with_gate(Some(gate));
    let open = NavLevel::new(&ground).with_nav_boxes(&water);
    let shut = NavLevel::new(&closed).with_nav_boxes(&water);
    let mut mesh = NavMesh::new(walker());
    let mut interests = Vec::new();
    for x in 0..12 {
        for z in 0..6 {
            if [x, z] != [6, 0] {
                interests.push(Interest {
                    at: vi(x * 8 + 4, 0, z * 8 + 4),
                    radius: Number::ZERO,
                });
            }
        }
    }
    let demand = Demand {
        allowance: u64::MAX,
        margin: Number::ZERO,
    };
    for _ in 0..2 {
        mesh.step(open, &interests, demand);
        ready(&mut mesh, open);
    }
    let saved = encoded(mesh.state());
    verify(&mut mesh, open);
    let before = mesh.coarse_edges_worked();
    interests.push(Interest {
        at: vi(52, 0, 4),
        radius: Number::ZERO,
    });
    mesh.step(open, &interests, demand);
    ready(&mut mesh, open);
    assert_eq!(before, mesh.coarse_edges_worked());
    assert_eq!(mesh.step(open, &interests, demand).usable, [[6, 0]]);
    assert_eq!(mesh.coarse_edges_worked() - before, 3);
    verify(&mut mesh, open);
    let before = mesh.coarse_edges_worked();
    assert_eq!(mesh.level_changed(gate.0, gate.1), [[4, 0]]);
    mesh.step(shut, &interests, demand);
    ready(&mut mesh, shut);
    assert_eq!(mesh.step(shut, &interests, demand).usable, [[4, 0]]);
    assert_eq!(mesh.coarse_edges_worked() - before, 3);
    verify(&mut mesh, shut);
    let before = mesh.coarse_edges_worked();
    interests.pop();
    assert_eq!(mesh.step(shut, &interests, demand).dropped, [[6, 0]]);
    assert_eq!(mesh.coarse_edges_worked(), before);
    verify(&mut mesh, shut);
    mesh.restore(&decode(&saved).expect("saved state"));
    ready(&mut mesh, open);
    assert_eq!(encoded(mesh.state()), saved);
    verify(&mut mesh, open);
}
