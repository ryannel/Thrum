//! WP8.1: a route whose goal has no nearest point walks as near as it can
//! and then rests, asking for no search until its goal moves past the
//! tolerance or a tile change can affect its answer; a route whose goal lies
//! beyond the built tiles waits at the frontier for the next tile; and
//! routes at rest take no turn from routes set after them.

use std::collections::BTreeMap;

use thrum_core::{
    StableId,
    profile::{Number, StateBytes, StateDecode, StateEncode, StateReader},
};
use thrum_nav::{
    Demand, Interest, NavLevel, NavMesh, NavState, Next, NoStore, PathOutcome, RouteRequest,
    TileBuilder,
};
use thrum_sim3d::{FixedLevel, Vector3};

use thrum_nav_fixtures::{
    levels::{n, ratio, v, walker},
    mover::step_toward,
    routes::{
        off_mesh_goals, pebble, rest_ground, rest_ground_with_pebble, rest_room_goal, rest_start,
    },
};

const ID: StableId = StableId(11);
const ALLOWANCE: u64 = 100_000;
/// A work limit no search on the rest ground reaches.
const UNREACHED: usize = 100_000;
const QUIET: usize = 100;

fn stride() -> Number {
    n(1) / n(5)
}

fn arrival() -> Number {
    ratio(1, 4)
}

fn flat(a: Vector3, b: Vector3) -> Number {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// A walker on a level, its mesh and its route pass, ticked by hand.
struct World {
    level: FixedLevel,
    mesh: NavMesh,
    foot: Vector3,
    served: usize,
    /// Tiles on demand round these points, once set.
    interests: Option<Vec<Interest>>,
    /// Tiles that became usable on the last tick.
    usable: usize,
}

impl World {
    fn whole() -> Self {
        let level = rest_ground();
        let mesh =
            NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
        Self {
            level,
            mesh,
            foot: rest_start(),
            served: 0,
            interests: None,
            usable: 0,
        }
    }

    /// The rest ground built on demand round the walker's start, ticked
    /// until no tile waits.
    fn on_demand(radius: Number) -> Self {
        let mut world = Self {
            level: rest_ground(),
            mesh: NavMesh::new(walker()),
            foot: rest_start(),
            served: 0,
            interests: Some(vec![Interest {
                at: rest_start(),
                radius,
            }]),
            usable: 0,
        };
        for _ in 0..16 {
            world.tick();
        }
        assert!(world.mesh.state().queue().is_empty(), "tiles still wait");
        world
    }

    fn demand() -> Demand {
        Demand {
            allowance: 1_000_000,
            margin: n(4),
        }
    }

    /// One tick: tiles on demand, the route pass, then one move towards the corner.
    fn tick(&mut self) -> Next {
        self.usable = 0;
        if let Some(interests) = &self.interests {
            let level = NavLevel::new(&self.level);
            let report = self.mesh.step(level, interests, Self::demand());
            self.usable = report.usable.len();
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
        let Some(route) = self.mesh.route(ID) else {
            return Next::Searching;
        };
        if let Next::Corner { at, .. } = route.next {
            let agent = walker();
            self.foot = step_toward(&self.level, &agent, agent.layers, self.foot, at, stride());
        }
        route.next
    }

    /// Ticks until the route gives No way, checking it gives only Searching
    /// and Corner on the way. Returns the point it gives.
    fn walk_to_no_way(&mut self, what: &str) -> Vector3 {
        for _ in 0..6_000 {
            match self.tick() {
                Next::NoWay { nearest } => return nearest,
                Next::Corner { .. } | Next::Searching => {}
                other => panic!("{what}: on the way the route gave {other:?}"),
            }
        }
        panic!("{what}: the route never gave No way");
    }

    /// Ticks the route `ticks` times, asserting it gives `step` every tick
    /// and is served no search.
    fn quiet(&mut self, ticks: usize, step: Next, what: &str) {
        let served = self.served;
        for tick in 0..ticks {
            let next = self.tick();
            assert_eq!(next, step, "{what}: tick {tick} of the rest");
            assert_eq!(
                self.served, served,
                "{what}: searched at rest on tick {tick}"
            );
        }
    }
}

fn tile_of(goal: Vector3) -> [i32; 2] {
    walker().tile_of(goal.x, goal.z)
}

/// The three goals off the mesh and the goal in the closed room, each with
/// no work limit its search reaches.
fn goals() -> Vec<(&'static str, Vector3)> {
    let mut goals = off_mesh_goals().to_vec();
    goals.push(("room", rest_room_goal()));
    goals
}

#[test]
fn the_three_goals_have_no_nearest_point_and_lie_inside_built_tiles() {
    let world = World::whole();
    for (what, goal) in off_mesh_goals() {
        assert_eq!(world.mesh.nearest_point(goal), None, "{what}");
        assert!(
            world.mesh.tile(tile_of(goal)).is_some(),
            "{what}: tile not built"
        );
    }
    assert!(world.mesh.nearest_point(rest_room_goal()).is_some());
}

#[test]
fn a_goal_off_the_mesh_is_walked_to_its_nearest_reachable_point_and_rests_there() {
    for (what, goal) in goals() {
        let mut world = World::whole();
        world.mesh.set_route(ID, RouteRequest::to(goal, arrival()));
        assert_eq!(world.tick(), Next::Searching, "{what}: the tick it is set");
        let nearest = world.walk_to_no_way(what);
        assert!(
            flat(world.foot, nearest) <= walker().radius,
            "{what}: the walker is not at the point"
        );
        assert_eq!(world.served, 1, "{what}: searched more than once");
        let direct = world
            .mesh
            .path(rest_start(), goal, UNREACHED)
            .expect("a path");
        assert!(direct.visited < UNREACHED, "{what}");
        assert_eq!(direct.outcome, PathOutcome::NoWay, "{what}");
        assert_eq!(direct.corners.last().copied(), Some(nearest), "{what}");
        let long = world
            .mesh
            .long_path(rest_start(), goal, UNREACHED)
            .expect("a long path");
        assert_eq!(long.outcome, PathOutcome::NoWay, "{what}");
        assert_eq!(long.corners.last().copied(), Some(nearest), "{what}");
        if goal == rest_room_goal() {
            // Prove the west and south approaches independently with
            // complete paths. Either side may win a tie.
            for point in [
                v(ratio(59, 2), nearest.y, goal.z),
                v(goal.x, nearest.y, ratio(43, 2)),
            ] {
                let approach = world.mesh.path(rest_start(), point, UNREACHED).unwrap();
                assert_eq!(approach.outcome, PathOutcome::Complete);
                assert_eq!(approach.corners.last(), Some(&point));
                assert!(
                    flat(nearest, goal) <= flat(point, goal),
                    "{nearest:?} loses to {point:?}"
                );
            }
        }
        world.quiet(QUIET, Next::NoWay { nearest }, what);
    }
}

/// A route to the goal with a search limit below the polygons its search
/// must visit to finish, walked until it rests.
fn limited(what: &str, goal: Vector3) -> (World, Vector3) {
    let mut world = World::whole();
    let finish = world
        .mesh
        .path(rest_start(), goal, UNREACHED)
        .expect("a path")
        .visited;
    let limit = u32::try_from(finish / 2).expect("a small level");
    assert!(limit > 1 && (limit as usize) < finish, "{what}: {finish}");
    world.mesh.set_route(
        ID,
        RouteRequest::to(goal, arrival()).with_search_limit(limit),
    );
    let nearest = world.walk_to_no_way(what);
    let route = world.mesh.route(ID).expect("the route");
    assert_eq!(route.outcome, Some(PathOutcome::Incomplete), "{what}");
    assert!(
        flat(world.foot, nearest) <= walker().radius,
        "{what}: No way {nearest:?} is not where the walker stands {:?}",
        world.foot
    );
    (world, nearest)
}

#[test]
fn a_search_limit_below_the_way_still_comes_to_rest_where_the_walker_stands() {
    for (what, goal) in off_mesh_goals() {
        let (mut world, nearest) = limited(what, goal);
        world.quiet(QUIET, Next::NoWay { nearest }, what);
    }
}

/// Every route at rest on the whole rest ground: each goal with no work
/// limit reached, and each off-mesh goal again with a limit below the way.
fn resting() -> Vec<(String, World, Vector3, Vector3)> {
    let mut out = Vec::new();
    for (what, goal) in goals() {
        let mut world = World::whole();
        world.mesh.set_route(ID, RouteRequest::to(goal, arrival()));
        let nearest = world.walk_to_no_way(what);
        out.push((what.to_owned(), world, goal, nearest));
    }
    for (what, goal) in off_mesh_goals() {
        let (world, nearest) = limited(what, goal);
        out.push((format!("{what} limited"), world, goal, nearest));
    }
    out
}

#[test]
fn a_goal_nudged_within_the_tolerance_every_tick_wakes_no_route_at_rest() {
    for (what, mut world, goal, nearest) in resting() {
        let served = world.served;
        for tick in 0..QUIET {
            let side = if tick % 2 == 0 {
                ratio(1, 8)
            } else {
                -ratio(1, 8)
            };
            world
                .mesh
                .set_route_goal(ID, goal + v(side, Number::ZERO, side));
            assert_eq!(world.tick(), Next::NoWay { nearest }, "{what}: tick {tick}");
            assert_eq!(
                world.served, served,
                "{what}: a nudge searched on tick {tick}"
            );
        }
    }
}

#[test]
fn a_goal_moved_past_the_tolerance_is_searched_for_once_on_the_next_tick() {
    for (what, mut world, goal, _) in resting() {
        let served = world.served;
        world
            .mesh
            .set_route_goal(ID, goal + v(Number::ZERO, n(2), Number::ZERO));
        world.tick();
        assert_eq!(
            world.served,
            served + 1,
            "{what}: not searched on the next tick"
        );
        let nearest = world.walk_to_no_way(&what);
        assert_eq!(
            world.served,
            served + 1,
            "{what}: searched again on the way"
        );
        world.quiet(QUIET, Next::NoWay { nearest }, &what);
    }
}

#[test]
fn a_piece_closing_over_the_walkers_tile_is_followed_by_one_search_once_it_returns() {
    let size = walker().tile_size();
    for (what, mut world, _, _) in resting() {
        // A pebble put down in the walker's tile, well away from it.
        let tile = tile_of(world.foot);
        let low = v(n(tile[0]) * size, Number::ZERO, n(tile[1]) * size);
        let (near, far) = (size * ratio(3, 16), size * ratio(13, 16));
        let at = [(near, near), (far, near), (near, far), (far, far)]
            .into_iter()
            .map(|(x, z)| low + v(x, Number::ZERO, z))
            .max_by_key(|at| flat(*at, world.foot).to_bits())
            .expect("four places");
        world.level = rest_ground_with_pebble(at);
        let (min, max) = pebble(at);
        let changed = world
            .mesh
            .piece_changed(NavLevel::new(&world.level), min, max);
        assert_eq!(
            changed,
            vec![tile],
            "{what}: the pebble changed other tiles"
        );
        let served = world.served;
        for tick in 0..20 {
            let next = world.tick();
            assert!(world.mesh.tile(tile).is_none());
            assert_eq!(
                next,
                Next::Searching,
                "{what}: tick {tick} with the tile absent"
            );
            assert_eq!(
                world.served, served,
                "{what}: searched with the tile absent"
            );
        }
        let built = world
            .mesh
            .build_pending(NavLevel::new(&world.level), &mut TileBuilder::default());
        assert_eq!(built, 1);
        world.tick();
        assert_eq!(
            world.served,
            served + 1,
            "{what}: no search once the tile returned"
        );
        let nearest = world.walk_to_no_way(&what);
        assert_eq!(
            world.served,
            served + 1,
            "{what}: searched again on the way"
        );
        world.quiet(QUIET, Next::NoWay { nearest }, &what);
    }
}

#[test]
fn a_goal_beyond_the_built_tiles_waits_at_the_frontier_until_the_next_tile_comes() {
    // Every tile within 26 of the start: as far east as x 32 past the
    // doorway, and not the goal's tile.
    let mut world = World::on_demand(n(26));
    let goal = v(n(36), Number::ZERO, n(8));
    let tile = tile_of(goal);
    assert!(
        world.mesh.state().slot(tile).is_none(),
        "the goal's tile is known"
    );
    world.mesh.set_route(ID, RouteRequest::to(goal, arrival()));
    // Walk until the route has stood at the frontier with nothing to walk to.
    let mut ticks = 0;
    loop {
        ticks += 1;
        assert!(ticks < 4_000, "never reached the frontier");
        let next = world.tick();
        let route = world.mesh.route(ID).expect("the route");
        assert_eq!(world.usable, 0, "a tile became usable while walking");
        match next {
            Next::Searching
                if route.outcome == Some(PathOutcome::Incomplete)
                    && route.corners_left.len() <= 1
                    && world.served >= 2 =>
            {
                break;
            }
            Next::Corner { .. } | Next::Searching => {}
            other => panic!("on the way the route gave {other:?}"),
        }
    }
    assert!(
        world.foot.x >= n(31),
        "the walker stopped short of the frontier at {:?}",
        world.foot
    );
    let served = world.served;
    world.quiet(QUIET, Next::Searching, "frontier");
    assert_eq!(world.usable, 0);
    // The next tile is wanted: it is admitted, then usable on the tick after.
    world.interests.as_mut().expect("on demand").push(Interest {
        at: goal,
        radius: Number::ONE,
    });
    let mut came = None;
    for tick in 0..10 {
        world.tick();
        if world.usable > 0 {
            came = Some(tick);
            assert_eq!(world.served, served + 1, "no search the tick the tile came");
            break;
        }
        assert_eq!(world.served, served, "searched before the tile came");
    }
    assert!(came.is_some(), "the tile never became usable");
    assert!(world.mesh.tile(tile).is_some());
    let mut ticks = 0;
    while world.tick() != Next::Arrived {
        ticks += 1;
        assert!(ticks < 2_000, "never walked on to the goal");
        assert_eq!(world.usable, 0);
    }
    assert_eq!(world.served, served + 1, "searched again on the way");
    assert!(flat(world.foot, goal) <= arrival());
}

#[test]
fn dropping_a_usable_tile_elsewhere_wakes_only_the_incomplete_route() {
    let (_, goal) = off_mesh_goals()[0];
    let distant = v(n(202), Number::ZERO, n(202));
    let distant_tile = tile_of(distant);
    for (limit, outcome, extra_searches) in [
        (1, PathOutcome::Incomplete, 1),
        (u32::try_from(UNREACHED).unwrap(), PathOutcome::NoWay, 0),
    ] {
        let mut world = World::on_demand(n(26));
        let interests = world.interests.as_mut().unwrap();
        interests.push(Interest {
            at: distant,
            radius: Number::ONE,
        });
        for _ in 0..4 {
            world.tick();
        }
        assert!(world.mesh.tile(distant_tile).is_some());
        world.mesh.set_route(
            ID,
            RouteRequest::to(goal, arrival()).with_search_limit(limit),
        );
        let nearest = world.walk_to_no_way("distant tile");
        let rest = Next::NoWay { nearest };
        assert_eq!(world.mesh.route(ID).unwrap().outcome, Some(outcome));
        world.quiet(QUIET, rest, "before the drop");
        let served = world.served;

        let interests = world.interests.as_mut().unwrap();
        interests.pop();
        let report = world
            .mesh
            .step(NavLevel::new(&world.level), interests, World::demand());
        assert_eq!(report.dropped, vec![distant_tile]);
        assert!(report.usable.is_empty() && report.admitted.is_empty());
        // Save before the route has its turn. The drop must still wake it
        // after restore, even though no further tile changes on that tick.
        let budget = 1 << 20;
        let mut bytes = StateBytes::new(budget);
        bytes.record(|digest| world.mesh.state().encode(digest));
        let bytes = bytes.into_bytes().unwrap();
        let restored = NavState::decode(&mut StateReader::new(&bytes, budget).unwrap()).unwrap();
        world.mesh.restore(&restored);
        let next = world.tick();
        assert_eq!(
            next,
            if outcome == PathOutcome::Incomplete {
                Next::Searching
            } else {
                rest
            }
        );
        assert_eq!(world.served, served + extra_searches, "{outcome:?}");
        world.quiet(QUIET, rest, "after the drop");
    }
}

/// Walkers on the whole rest ground, each with its own place.
struct Crowd {
    level: FixedLevel,
    mesh: NavMesh,
    feet: BTreeMap<StableId, Vector3>,
}

impl Crowd {
    fn new() -> Self {
        let level = rest_ground();
        let mesh =
            NavMesh::build_whole(NavLevel::new(&level), walker(), &mut TileBuilder::default());
        Self {
            level,
            mesh,
            feet: BTreeMap::new(),
        }
    }

    /// One tick: the route pass, then one move for every walker given a corner.
    fn tick(&mut self, allowance: u64) -> Vec<StableId> {
        let feet = self.feet.clone();
        let report = self
            .mesh
            .route_pass(&|id| feet.get(&id).copied(), allowance, |jobs, run| {
                jobs.iter_mut().for_each(run);
            });
        let agent = walker();
        for (id, foot) in &mut self.feet {
            if let Some(Next::Corner { at, .. }) = self.mesh.next_step(*id) {
                *foot = step_toward(&self.level, &agent, agent.layers, *foot, at, stride());
            }
        }
        report.served_routes
    }
}

/// The tick, counted from the tick they are set, on which each of 16 routes
/// is served its path under an allowance that serves one search a tick.
fn sixteen_served(crowd: &mut Crowd) -> BTreeMap<StableId, usize> {
    let mut out = BTreeMap::new();
    for k in 0..16 {
        let id = StableId(100 + k);
        let k = i32::try_from(k).expect("few");
        let start = v(n(2 + (k % 4) * 4), Number::ZERO, n(2 + (k / 4) * 3));
        let goal = v(n(28 + (k % 4) * 2), Number::ZERO, n(2 + (k % 8)));
        crowd.feet.insert(id, start);
        crowd.mesh.set_route(id, RouteRequest::to(goal, arrival()));
    }
    for tick in 0..32 {
        for id in crowd.tick(1) {
            assert!(id.0 >= 100, "a route at rest was served on tick {tick}");
            out.insert(id, tick);
        }
    }
    assert_eq!(out.len(), 16, "not every route was served: {out:?}");
    out
}

#[test]
fn routes_at_rest_take_no_turn_from_routes_set_after_them() {
    let mut alone = Crowd::new();
    let without = sixteen_served(&mut alone);
    let mut crowd = Crowd::new();
    for (k, (_, goal)) in (0u8..).zip(off_mesh_goals()) {
        let id = StableId(1 + u128::from(k));
        crowd.feet.insert(
            id,
            rest_start() + v(Number::ZERO, Number::ZERO, n(2 * i32::from(k))),
        );
        crowd.mesh.set_route(id, RouteRequest::to(goal, arrival()));
    }
    let resting = |crowd: &Crowd| {
        (1..=3).all(|k| matches!(crowd.mesh.next_step(StableId(k)), Some(Next::NoWay { .. })))
    };
    let mut ticks = 0;
    while !resting(&crowd) {
        ticks += 1;
        assert!(ticks < 6_000, "the three routes never came to rest");
        crowd.tick(ALLOWANCE);
    }
    let with = sixteen_served(&mut crowd);
    assert_eq!(with, without);
    assert!(resting(&crowd));
}
