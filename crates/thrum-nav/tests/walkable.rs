//! WP1.1: the mesh holds the design's named ground and agrees with the kinematic move.

use thrum_nav::TileBuilder;

use thrum_nav_fixtures::{
    levels::{Expect, agents, judge, mesh_of, mesh_reach_x, n, named_ground, v},
    mover::carry,
};

#[test]
fn named_ground_holds_for_both_nav_agents() {
    let mut builder = TileBuilder::default();
    let mut failures = Vec::new();
    for (agent_name, agent) in agents() {
        for case in named_ground(&agent) {
            let mesh = mesh_of(&case, agent, &mut builder);
            if !judge(&case, &mesh) {
                failures.push(format!("{agent_name} {}", case.name));
            }
        }
    }
    assert!(failures.is_empty(), "named ground failed: {failures:?}");
}

#[test]
fn a_mover_carried_along_each_walkable_path_arrives() {
    let mut builder = TileBuilder::default();
    let mut failures = Vec::new();
    for (agent_name, agent) in agents() {
        for case in named_ground(&agent) {
            let goal = match case.expect {
                Expect::Open => case.goal,
                Expect::Ledge => {
                    let mesh = mesh_of(&case, agent, &mut builder);
                    let x = mesh_reach_x(&mesh).expect("the ledge has ground");
                    v(x, case.goal.y, n(0))
                }
                Expect::Closed => continue,
            };
            let mesh = mesh_of(&case, agent, &mut builder);
            let path = mesh
                .path(case.start, goal, 10_000)
                .expect("the start is on the mesh");
            assert!(path.is_complete(), "{agent_name} {}: {path:?}", case.name);
            let carried = carry(&case.level(), &agent, &path);
            if !carried.arrived {
                failures.push(format!(
                    "{agent_name} {}: stopped at {:?} on {:?}",
                    case.name, carried.end, path.corners
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_walker_follows_a_path_across_hills_round_the_boulder_and_up_the_step() {
    let fixed = thrum_nav_fixtures::levels::trek();
    let level = thrum_nav::NavLevel::new(&fixed);
    for (agent_name, agent) in agents() {
        let mesh = thrum_nav::NavMesh::build_whole(level, agent, &mut TileBuilder::default());
        let start = thrum_nav_fixtures::levels::vi(2, 0, 2);
        let goal = v(
            thrum_nav_fixtures::levels::ratio(57, 2),
            thrum_nav_fixtures::levels::ratio(1, 5),
            thrum_nav_fixtures::levels::ratio(57, 2),
        );
        let path = mesh
            .path(start, goal, 100_000)
            .expect("the start is on the mesh");
        assert!(path.is_complete(), "{agent_name}: {path:?}");
        let end = *path.corners.last().expect("an end");
        // Polygons carry no detail heights, so the end's height may sit up to a
        // step below the terrace; across the ground it is on the terrace.
        assert!(end.x > n(26) && end.z > n(26), "{agent_name}: {end:?}");
        for pair in path.corners.windows(2) {
            assert!(
                mesh.straight_walk(pair[0], pair[1]),
                "{agent_name}: {pair:?}"
            );
        }
        // Round the boulder: the diagonal through it bends.
        assert!(path.corners.len() > 2, "{agent_name}: {path:?}");
        let carried = carry(&fixed, &agent, &path);
        assert!(
            carried.arrived,
            "{agent_name}: stopped at {:?} on {:?}",
            carried.end, path.corners
        );
        assert!(carried.ticks > 0);
        assert!(
            carried.end.y > thrum_nav_fixtures::levels::ratio(3, 20),
            "{agent_name}: not up the step {:?}",
            carried.end
        );
    }
}
