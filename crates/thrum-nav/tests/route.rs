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

/// Ticks until the route gives Arrived, checking on every tick that gives
/// it that the walker is within the arrival distance of the goal as it is.
fn arrive_checked(world: &mut World, goal: Vector3, arrival: Number, what: &str) -> usize {
    for ticks in 0..3_000 {
        if world.tick() == Next::Arrived {
            let off = flat(world.foot, goal);
            assert!(
                off <= arrival,
                "{what}: Arrived {off:?} from the goal, arrival {arrival:?}"
            );
            return ticks;
        }
    }
    panic!("{what}: never arrived");
}

/// The move of a goal, in eighths of a turn and a share of the tolerance.
fn nudge(eighth: usize, length: Number) -> Vector3 {
    let (x, z) = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ][eighth];
    let along = Vector3::new(n(x), Number::ZERO, n(z));
    along * (length / along.length())
}

/// A goal moved by less than its tolerance keeps the held path, and the route
/// still gives Arrived only within the arrival distance of the goal as it is,
/// whatever the arrival distance, the tolerance (the default, equal to the
/// arrival distance, and larger), the direction and length of the move, and
/// whether it moves as the walker sets out, on the last stretch, or after it
/// has arrived. Every moved goal here lies in open ground the held end can
/// walk straight to, so it costs no search.
#[test]
fn a_goal_moved_within_the_tolerance_is_arrived_at_where_it_is_now() {
    // One mesh for every case: the level never changes, and each case starts
    // a new route from the start.
    let mut world = World::new();
    let mut cases = 0;
    for (arrival, tolerances) in [
        (ratio(1, 4), [ratio(1, 4), n(2)]),
        (ratio(1, 2), [ratio(1, 2), n(2)]),
    ] {
        for tolerance in tolerances {
            for eighth in 0..8 {
                // Half the tolerance, or nearly all of it, by turns.
                for share in [if eighth % 2 == 0 {
                    ratio(1, 2)
                } else {
                    ratio(19, 20)
                }] {
                    for when in ["setting out", "last stretch", "arrived"] {
                        let what = format!(
                            "arrival {arrival:?} tolerance {tolerance:?} eighth {eighth} share {share:?} {when}"
                        );
                        world.mesh.clear_route(ID);
                        world.foot = route_start();
                        let request =
                            RouteRequest::to(route_goal(), arrival).with_tolerance(tolerance);
                        world.mesh.set_route(ID, request);
                        let moved = route_goal() + nudge(eighth, tolerance * share);
                        match when {
                            "setting out" => {
                                world.tick();
                                world.tick();
                            }
                            "last stretch" => {
                                let mut ticks = 0;
                                while !matches!(world.tick(), Next::Corner { last: true, .. }) {
                                    ticks += 1;
                                    assert!(ticks < 3_000, "{what}: no last corner");
                                }
                            }
                            _ => {
                                arrive_checked(&mut world, route_goal(), arrival, &what);
                            }
                        }
                        let served = world.served;
                        assert!(world.mesh.set_route_goal(ID, moved));
                        arrive_checked(&mut world, moved, arrival, &what);
                        let searches = world.served - served;
                        assert_eq!(searches, 0, "{what}: searched {searches} times");
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 2 * 2 * 8 * 3);
}

/// A goal nudged on every tick of the last stretch, as a game follows a
/// slowly moving target, by nine tenths of the tolerance in all: the route
/// keeps its path, and arrives within the arrival distance of where the goal
/// stops, not at the end of the path it holds.
#[test]
fn a_goal_nudged_every_tick_is_arrived_at_where_it_stops() {
    let arrival = ratio(1, 4);
    let mut world = World::new();
    world.mesh.set_route(
        ID,
        RouteRequest::to(route_goal(), arrival).with_tolerance(n(1)),
    );
    while !matches!(world.tick(), Next::Corner { last: true, .. }) {}
    let mut goal = route_goal();
    for _ in 0..9 {
        goal = goal + Vector3::new(Number::ZERO, Number::ZERO, ratio(1, 10));
        world.mesh.set_route_goal(ID, goal);
        if world.tick() == Next::Arrived {
            assert!(
                flat(world.foot, goal) <= arrival,
                "Arrived behind the moving goal"
            );
        }
    }
    arrive_checked(&mut world, goal, arrival, "nudged");
}

/// A goal moved past the tolerance after the walker arrived: while its search
/// waits for the allowance, the route is not Arrived at the old goal, and the
/// walker stands.
#[test]
fn an_arrived_route_whose_goal_moves_far_is_not_arrived_while_its_search_waits() {
    let arrival = ratio(1, 4);
    let mut world = World::new();
    world
        .mesh
        .set_route(ID, RouteRequest::to(route_goal(), arrival));
    arrive_checked(&mut world, route_goal(), arrival, "first goal");
    let far = route_goal() + Vector3::new(Number::ZERO, Number::ZERO, n(6));
    world.mesh.set_route_goal(ID, far);
    let foot = world.foot;
    for _ in 0..5 {
        let report = world.mesh.route_pass(&|_| Some(foot), 0, |jobs, run| {
            jobs.iter_mut().for_each(run);
        });
        assert_eq!(report.served, 0);
        assert_eq!(report.waiting, 1, "the moved goal asks for a search");
        let next = world.mesh.route(ID).expect("the route").next;
        assert!(
            !matches!(next, Next::Arrived),
            "Arrived {:?} from the moved goal while its search waits",
            flat(foot, far)
        );
    }
    arrive_checked(&mut world, far, arrival, "moved goal");
}

/// A game follows a moving target by setting the route's goal on every tick,
/// each move far below the tolerance. The route searches only as often as the
/// target's drift passes the tolerance, the walker stands on no more ticks
/// than it searches, it closes on a target slower than itself, and it is
/// never Arrived outside the arrival distance. Arrival distances at, below
/// and above the walker's radius, tolerances from the default to four times
/// the arrival distance, two speeds, and a target that keeps turning.
#[test]
fn a_goal_following_a_moving_target_searches_only_as_its_drift_passes_the_tolerance() {
    let mut world = World::new();
    let west = Vector3::new(n(-1), Number::ZERO, Number::ZERO);
    let north = Vector3::new(Number::ZERO, Number::ZERO, n(1));
    let north_west = nudge(3, n(1));
    let ticks = 100;
    let mut cases = 0;
    for (arrival, tolerance) in [
        (ratio(1, 4), ratio(1, 4)),
        (ratio(1, 4), n(1)),
        (ratio(1, 2), n(2)),
        (n(1), n(1)),
    ] {
        for speed in [ratio(1, 20), ratio(1, 10)] {
            for (course, way) in [
                ("west", [west, west]),
                ("north-west", [north_west, north_west]),
                ("north", [north, north]),
                ("zigzag", [west, north]),
            ] {
                let what =
                    format!("arrival {arrival:?} tolerance {tolerance:?} speed {speed:?} {course}");
                world.mesh.clear_route(ID);
                world.foot = route_start();
                world.mesh.set_route(
                    ID,
                    RouteRequest::to(route_goal(), arrival).with_tolerance(tolerance),
                );
                arrive_checked(&mut world, route_goal(), arrival, &what);
                let served = world.served;
                let (mut goal, mut drift, mut standing) = (route_goal(), Number::ZERO, 0);
                for tick in 0..ticks {
                    goal = goal + way[(tick / 25) % 2] * speed;
                    drift = drift + speed;
                    assert!(world.mesh.set_route_goal(ID, goal));
                    match world.tick() {
                        Next::Arrived => {
                            let off = flat(world.foot, goal);
                            assert!(off <= arrival, "{what}: Arrived {off:?} from the goal");
                        }
                        Next::Searching => standing += 1,
                        Next::Corner { .. } => {}
                        other => panic!("{what}: {other:?}"),
                    }
                }
                let searches = world.served - served;
                let most = usize::try_from((drift / tolerance).floor().to_i32())
                    .expect("a small count")
                    + 1;
                assert!(
                    searches <= most,
                    "{what}: {searches} searches, at most {most}"
                );
                assert!(
                    standing <= searches,
                    "{what}: stood {standing} ticks for {searches} searches"
                );
                let gap = flat(world.foot, goal);
                assert!(
                    gap <= arrival + speed * n(2),
                    "{what}: {gap:?} behind a target slower than the walker"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 4 * 2 * 4);
}

/// A goal moved within the tolerance to ground the held end cannot walk
/// straight to, across the wall: the route searches for the goal's own way,
/// round through the doorway, and arrives there.
#[test]
fn a_goal_moved_within_the_tolerance_behind_a_wall_searches_and_arrives_round_it() {
    let arrival = ratio(1, 4);
    let mut world = World::new();
    let near = Vector3::new(n(27), Number::ZERO, n(10));
    let behind = Vector3::new(n(22), Number::ZERO, n(10));
    world
        .mesh
        .set_route(ID, RouteRequest::to(near, arrival).with_tolerance(n(6)));
    while !matches!(world.tick(), Next::Corner { last: true, .. }) {}
    let served = world.served;
    assert!(world.mesh.set_route_goal(ID, behind));
    arrive_checked(&mut world, behind, arrival, "behind the wall");
    assert_eq!(
        world.served - served,
        1,
        "one search for the goal's own way"
    );
}

#[test]
fn a_no_way_goal_nudged_within_the_tolerance_keeps_no_way_and_searches_no_more() {
    let mut world = World::new();
    world.mesh.set_route(
        ID,
        RouteRequest::to(room_goal(), ratio(1, 4)).with_tolerance(n(1)),
    );
    let mut ticks = 0;
    while !matches!(world.tick(), Next::NoWay { .. }) {
        ticks += 1;
        assert!(ticks < 2_000, "never gave No way");
    }
    let served = world.served;
    let nudge = ratio(1, 20);
    for t in 0..100 {
        // Back and forth along the room, never more than 0.5 m from where
        // the search was for.
        let dz = if (t / 10) % 2 == 0 { nudge } else { -nudge };
        let goal = world.mesh.route(ID).expect("the route").request.goal
            + Vector3::new(Number::ZERO, Number::ZERO, dz);
        assert!(world.mesh.set_route_goal(ID, goal));
        let next = world.tick();
        assert!(matches!(next, Next::NoWay { .. }), "tick {t} gave {next:?}");
    }
    assert_eq!(
        world.served, served,
        "a nudge within the tolerance searched"
    );
    // A move past the tolerance asks again.
    let goal = room_goal() + Vector3::new(Number::ZERO, Number::ZERO, n(2));
    assert!(world.mesh.set_route_goal(ID, goal));
    assert_eq!(
        world.tick(),
        Next::Searching,
        "a move past the tolerance kept the old No way"
    );
    for _ in 0..5 {
        world.tick();
    }
    assert_eq!(
        world.served,
        served + 1,
        "a move past the tolerance did not search"
    );
}
