//! WP7.1: a character that holds a route and is carried by SIM-3D's
//! kinematic move towards each corner the route gives reaches its goal. The
//! walker's rule here reads only the route's next step: it holds no path and
//! asks no query.

use thrum_core::{StableId, profile::Number};
use thrum_nav::{
    Demand, Interest, NavLevel, NavMesh, Next, NoStore, PathOutcome, RouteRequest, TileBuilder,
};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio, walker},
    mover::step_toward,
    routes::{room_goal, route_block, route_goal, route_ground, route_ground_blocked, route_start},
};

const ID: StableId = StableId(11);
const ALLOWANCE: u64 = 100_000;

fn stride() -> Number {
    n(1) / n(5)
}

/// A walker on the route ground, its mesh and its route pass, ticked by hand.
struct World {
    level: FixedLevel,
    mesh: NavMesh,
    foot: Vector3,
    served: usize,
    /// Credit per tick for tiles on demand, once something changes.
    demand: Option<Demand>,
}

impl World {
    fn new() -> Self {
        let level = route_ground();
        let mesh =
            NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
        Self {
            level,
            mesh,
            foot: route_start(),
            served: 0,
            demand: None,
        }
    }

    /// One tick: tiles, the route pass, then one move towards the corner.
    fn tick(&mut self) -> Next {
        if let Some(demand) = self.demand {
            let level = NavLevel::new(&self.level);
            let interest = Interest {
                at: Vector3::new(n(24), Number::ZERO, n(16)),
                radius: n(100),
            };
            self.mesh.step(level, &[interest], demand);
            self.mesh.ready(level, &NoStore, |jobs, build| {
                jobs.iter_mut().for_each(build);
            });
        }
        let foot = self.foot;
        let report = self
            .mesh
            .route_pass(&|_| Some(foot), ALLOWANCE, |jobs, run| {
                jobs.iter_mut().for_each(run);
            });
        self.served += report.served;
        let route = self.mesh.route(ID).expect("the route");
        let next = route.next;
        if let (Next::Corner { at, .. }, false) = (next, route.suspended) {
            let agent = walker();
            self.foot = step_toward(&self.level, &agent, agent.layers, self.foot, at, stride());
        }
        next
    }
}

fn flat(a: Vector3, b: Vector3) -> Number {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

#[test]
fn a_route_searches_walks_corner_to_corner_and_arrives() {
    let mut world = World::new();
    let arrival = ratio(1, 4);
    world
        .mesh
        .set_route(ID, RouteRequest::to(route_goal(), arrival));
    assert_eq!(world.tick(), Next::Searching, "the tick a route is set");
    assert_eq!(world.foot, route_start(), "no corner on the tick it is set");
    let mut lasts = 0;
    let mut ticks = 0;
    loop {
        ticks += 1;
        assert!(ticks < 2_000, "never arrived");
        match world.tick() {
            Next::Corner { last, .. } => lasts += usize::from(last),
            Next::Arrived => break,
            other => panic!("on the way the route gave {other:?}"),
        }
    }
    assert!(lasts > 0, "no corner said it was the last");
    assert!(flat(world.foot, route_goal()) <= arrival);
    assert_eq!(world.served, 1);
    assert_eq!(world.tick(), Next::Arrived);
}

#[test]
fn a_goal_moved_past_the_tolerance_searches_again_and_a_small_move_does_not() {
    let mut world = World::new();
    let request = RouteRequest::to(route_goal(), ratio(1, 4)).with_tolerance(n(1));
    world.mesh.set_route(ID, request);
    for _ in 0..40 {
        world.tick();
    }
    assert_eq!(world.served, 1);
    let goal = route_goal();
    world.mesh.set_route_goal(
        ID,
        goal + Vector3::new(ratio(1, 2), Number::ZERO, Number::ZERO),
    );
    for _ in 0..5 {
        world.tick();
    }
    assert_eq!(world.served, 1, "a move within the tolerance searched");
    world
        .mesh
        .set_route_goal(ID, goal + Vector3::new(Number::ZERO, Number::ZERO, n(4)));
    for _ in 0..5 {
        world.tick();
    }
    assert_eq!(world.served, 2, "a move past the tolerance did not search");
    let mut ticks = 0;
    while world.tick() != Next::Arrived {
        ticks += 1;
        assert!(ticks < 2_000, "never arrived at the moved goal");
    }
    assert!(
        flat(
            world.foot,
            goal + Vector3::new(Number::ZERO, Number::ZERO, n(4))
        ) <= ratio(1, 4)
    );
}

#[test]
fn a_goal_in_the_closed_room_gives_no_way_at_the_nearest_reachable_point() {
    let mut world = World::new();
    world
        .mesh
        .set_route(ID, RouteRequest::to(room_goal(), ratio(1, 4)));
    let mut nearest = None;
    for _ in 0..2_000 {
        match world.tick() {
            Next::NoWay { nearest: point } => {
                nearest = Some(point);
                break;
            }
            Next::Corner { .. } | Next::Searching => {}
            other => panic!("unexpected step {other:?}"),
        }
    }
    let nearest = nearest.expect("the route gave No way");
    assert!(
        flat(world.foot, nearest) <= walker().radius,
        "the walker is not at the point"
    );
    let direct = world
        .mesh
        .path(route_start(), room_goal(), 100_000)
        .expect("a path");
    assert_eq!(direct.outcome, PathOutcome::NoWay);
    assert_eq!(direct.corners.last().copied(), Some(nearest));
}

#[test]
fn an_incomplete_path_is_followed_to_its_end_then_searched_again() {
    let mut world = World::new();
    world.mesh.set_route(
        ID,
        RouteRequest::to(route_goal(), ratio(1, 4)).with_search_limit(6),
    );
    let mut searching_after_start = 0;
    let mut ticks = 0;
    loop {
        ticks += 1;
        assert!(ticks < 4_000, "never arrived");
        let outcome = world.mesh.route(ID).and_then(|r| r.outcome);
        match world.tick() {
            Next::Arrived => break,
            Next::Searching if outcome == Some(PathOutcome::Incomplete) => {
                searching_after_start += 1;
            }
            _ => {}
        }
    }
    assert!(world.served > 1, "searched {} times", world.served);
    assert!(searching_after_start > 0);
}

#[test]
fn a_block_over_the_held_path_stops_the_route_at_its_tile_until_it_returns() {
    let mut world = World::new();
    world
        .mesh
        .set_route(ID, RouteRequest::to(route_goal(), ratio(1, 4)));
    while world.foot.x < n(26) {
        world.tick();
    }
    let served = world.served;
    // A rule closes the block: the tiles its bounds reach answer as absent.
    world.level = route_ground_blocked();
    let (min, max) = route_block();
    let changed = world
        .mesh
        .piece_changed(NavLevel::new(&world.level), min, max);
    assert!(changed.iter().all(|t| t[0] == 4), "{changed:?}");
    world.demand = Some(Demand {
        allowance: 300,
        margin: n(100),
    });
    let mut waited = 0;
    let mut ticks = 0;
    loop {
        ticks += 1;
        assert!(ticks < 4_000, "never arrived");
        let next = world.tick();
        // Absent after this tick's tiles were readied.
        let absent = changed.iter().any(|&t| world.mesh.tile(t).is_none());
        if absent {
            match next {
                Next::Corner { at, .. } => assert!(at.x <= n(32), "a corner past the tile: {at:?}"),
                Next::Searching => waited += 1,
                other => panic!("unexpected step {other:?}"),
            }
            assert!(
                world.foot.x <= n(32) + ratio(1, 64),
                "walked into the absent tile"
            );
            assert_eq!(world.served, served, "searched while the tile was absent");
        }
        if next == Next::Arrived {
            break;
        }
        let dx = (min.x - world.foot.x)
            .max(world.foot.x - max.x)
            .max(Number::ZERO);
        let dz = (min.z - world.foot.z)
            .max(world.foot.z - max.z)
            .max(Number::ZERO);
        let inside = (dx * dx + dz * dz).sqrt() < walker().radius - ratio(1, 64);
        assert!(!inside, "walked through the block at {:?}", world.foot);
    }
    assert!(waited > 0, "the route never waited at the tile");
    assert_eq!(
        world.served,
        served + 1,
        "the route did not search again once"
    );
}

#[test]
fn a_suspended_route_waits_and_goes_on_from_where_it_was() {
    let mut world = World::new();
    world
        .mesh
        .set_route(ID, RouteRequest::to(route_goal(), ratio(1, 4)));
    world.mesh.suspend_route(ID, true);
    for _ in 0..5 {
        world.tick();
    }
    assert_eq!(world.served, 0, "a suspended route searched");
    world.mesh.suspend_route(ID, false);
    for _ in 0..30 {
        world.tick();
    }
    let before = world.mesh.route(ID).expect("a route");
    let foot = world.foot;
    world.mesh.suspend_route(ID, true);
    for _ in 0..5 {
        world.tick();
    }
    let during = world.mesh.route(ID).expect("a route");
    assert_eq!(world.foot, foot, "a suspended route moved its walker");
    assert_eq!(
        (during.next, during.corners_left.clone()),
        (before.next, before.corners_left)
    );
    world.mesh.suspend_route(ID, false);
    let mut ticks = 0;
    while world.tick() != Next::Arrived {
        ticks += 1;
        assert!(ticks < 2_000);
    }
    assert_eq!(world.served, 1);
}

#[test]
fn a_cleared_route_leaves_nothing_in_the_nav_state() {
    let mut world = World::new();
    let empty = world.mesh.state().clone();
    world
        .mesh
        .set_route(ID, RouteRequest::to(route_goal(), ratio(1, 4)));
    for _ in 0..10 {
        world.tick();
    }
    assert!(world.mesh.route(ID).is_some());
    assert!(world.mesh.clear_route(ID));
    assert_eq!(world.mesh.route(ID), None);
    assert_eq!(world.mesh.state().routed().count(), 0);
    assert_eq!(world.mesh.state(), &empty);
}
