//! The ground people walk on: the way a shared tree gives is the way a search for one gives, a step
//! never leaves the ground, and a tile put in again joins as it did.

use thrum_core::profile::{Number, Vector, random, rotate_vector};
use thrum_nav::{
    Ground, MadeTile, NavAgent, NavLevel, NavMesh, NavSolid, PathOutcome, Spot, TileBuilder, Tree,
    level_tiles, tile_price,
};
use thrum_nav_fixtures::{
    levels::{n, query_ground, ratio, solid, v, walker},
    routes::{DOOR, LOCKED, gate_rooms, room_gates},
};
use thrum_sim3d::{FixedLevel, Piece, PieceBuilder, Vector3};

fn mesh_and_ground() -> (NavMesh, Ground) {
    let fixed = query_ground();
    let level = NavLevel::new(&fixed);
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    let mut ground = Ground::new(walker());
    let tiles: Vec<_> = mesh
        .tiles()
        .map(|tile| MadeTile::new(&walker(), tile.clone()))
        .collect();
    ground.put(&tiles);
    (mesh, ground)
}

fn spots(ground: &Ground, count: u64) -> Vec<Spot> {
    (0..count)
        .filter_map(|i| {
            let [x, z] = [(0, 42), (1, 24)].map(|(axis, wide)| random(7, i, 0, axis) * n(wide));
            ground.nearest(v(x, Number::ZERO, z), [n(2), n(4)], |_| true)
        })
        .collect()
}

fn across(a: Vector3, b: Vector3) -> Number {
    v(a.x - b.x, Number::ZERO, a.z - b.z).length()
}

#[test]
fn a_shared_tree_leads_as_a_search_of_ones_own_does() {
    let (mesh, ground) = mesh_and_ground();
    let spots = spots(&ground, 60);
    let mut walked = 0;
    for goal in spots.iter().step_by(10) {
        let mut tree = Tree::new(&ground, goal.poly);
        for from in &spots {
            let joined = ground.island(from.poly) == ground.island(goal.poly);
            let path = mesh
                .path(from.at, goal.at, 1 << 14)
                .expect("ground at both");
            assert_eq!(joined, path.outcome == PathOutcome::Complete);
            assert_eq!(
                tree.grow_to(&ground, from.poly, &mut u32::MAX.clone()),
                joined
            );
            if !joined {
                continue;
            }
            let own = path
                .corners
                .windows(2)
                .fold(Number::ZERO, |sum, pair| sum + (pair[1] - pair[0]).length());
            let shared = tree
                .walk(&ground, *from, goal.at)
                .expect("the way is known");
            // Both guess where a way crosses a gap, so neither is always the shorter.
            assert!(
                shared <= own * ratio(11, 10) + n(1),
                "{shared:?} against {own:?} from {from:?} to {goal:?}"
            );
            walked += 1;
        }
    }
    assert!(walked > 100, "{walked}");
}

/// Open ground is cut into tiles that nobody should see in the way he walks.
#[test]
fn a_way_over_open_ground_is_straight() {
    let ground = floor_with(&[]);
    let place = |i: u64| {
        let [x, z] = [0, 1].map(|axis| (random(3, i, 0, axis) - ratio(1, 2)) * n(38));
        ground.nearest(v(x, Number::ZERO, z), [n(1), n(1)], |_| true)
    };
    for goal in (0..12).filter_map(place) {
        let mut tree = Tree::new(&ground, goal.poly);
        for from in (100..180).filter_map(place) {
            let (mut at, mut walked) = (from, Number::ZERO);
            while across(at.at, goal.at) > ratio(1, 20) {
                assert!(tree.grow_to(&ground, at.poly, &mut u32::MAX.clone()));
                let lead = tree.lead(&ground, at, goal.at).expect("the way is known");
                let length = across(lead.corner, at.at);
                let step = ratio(1, 4).min(length);
                at = ground.slide(at, at.at + (lead.corner - at.at) * (step / length));
                walked = walked + step;
            }
            let straight = across(from.at, goal.at);
            assert!(
                walked <= straight * ratio(101, 100) + ratio(1, 10),
                "{walked:?} for {straight:?} from {from:?} to {goal:?}"
            );
        }
    }
}

#[test]
fn a_lead_followed_on_the_ground_gets_there() {
    let (_, ground) = mesh_and_ground();
    let spots = spots(&ground, 60);
    let pairs = spots
        .iter()
        .flat_map(|from| spots.iter().step_by(7).map(move |goal| [*from, *goal]));
    for [from, goal] in pairs {
        if ground.island(from.poly) != ground.island(goal.poly) {
            continue;
        }
        let mut tree = Tree::new(&ground, goal.poly);
        assert!(tree.grow_to(&ground, from.poly, &mut u32::MAX.clone()));
        let long = tree.walk(&ground, from, goal.at).expect("the way is known");
        let mut at = from;
        let mut steps = 0;
        while across(at.at, goal.at) > ratio(1, 20) {
            let lead = tree.lead(&ground, at, goal.at).expect("the way is known");
            let way = lead.corner - at.at;
            let length = across(lead.corner, at.at);
            let step = ratio(1, 20).min(length);
            let to = at.at + way * (step / length.max(ratio(1, 1000)));
            at = ground.slide(at, to);
            assert!(tree.grow_to(&ground, at.poly, &mut u32::MAX.clone()));
            let stands = ground.nearest(at.at, [ratio(1, 50), ratio(1, 5)], |_| true);
            assert!(stands.is_some(), "{at:?} is off the ground");
            steps += 1;
            assert!(
                n(steps) * ratio(1, 20) < long * ratio(11, 10) + n(1),
                "{from:?} to {goal:?} is {long:?} and he is at {at:?} after {steps} steps"
            );
        }
    }
}

#[test]
fn a_step_never_leaves_the_ground() {
    let (_, ground) = mesh_and_ground();
    for (who, spot) in spots(&ground, 30).into_iter().enumerate() {
        let mut at = spot;
        for i in 0..200 {
            let [x, z] = [2, 3].map(|axis| random(who as u64, i / 20, 0, axis) - ratio(1, 2));
            at = ground.slide(at, at.at + v(x, Number::ZERO, z) * ratio(1, 5));
            let on = ground.nearest(at.at, [ratio(1, 50), ratio(1, 50)], |_| true);
            assert!(on.is_some(), "{who} at {at:?} after {i} steps");
        }
    }
}

#[test]
fn a_step_as_high_as_the_agent_climbs_is_walked_up() {
    let agent = NavAgent::new(
        ratio(7, 20),
        ratio(9, 5),
        ratio(3, 10),
        ratio(7, 10),
        u64::MAX,
    )
    .expect("a valid agent");
    let mut b = PieceBuilder::default();
    let stair = |b: &mut PieceBuilder, i: i32| {
        solid(b, v(n(i), n(-1), n(0)), v(n(i + 1), ratio(3 * i, 10), n(3)))
    };
    let pieces: Vec<_> = (0..6).map(|i| stair(&mut b, i)).collect();
    let fixed = FixedLevel::assemble(&pieces);
    let level = NavLevel::new(&fixed);
    let mut ground = Ground::new(agent);
    let mut builder = TileBuilder::default();
    let tiles: Vec<_> = level_tiles(level, &agent)
        .into_iter()
        .map(|tile| MadeTile::new(&agent, builder.build(level, &agent, tile)))
        .collect();
    ground.put(&tiles);
    let [low, high] = [(1, 0), (11, 15)].map(|(x, y)| {
        let at = v(ratio(x, 2), ratio(y, 10), ratio(3, 2));
        ground
            .nearest(at, [ratio(1, 10), ratio(1, 10)], |_| true)
            .expect("a stair")
    });
    assert_eq!(ground.island(low.poly), ground.island(high.poly));
    assert!(ground.slide(low, high.at).at.y > ratio(7, 5));
}

#[test]
fn a_crate_is_a_wall_and_the_numbers_of_layers_tell_nothing() {
    let mut b = PieceBuilder::default();
    let floors = [0, 5].map(|layer| {
        b.solid_box(
            layer,
            v(n(4), n(-1), n(4)),
            [(n(8), 0), (n(1), 1), (n(8), 2)].map(|(half, axis)| Vector3::AXES[axis] * half),
        )
        .expect("a floor")
    });
    let crates = [NavSolid {
        center: v(n(4), ratio(1, 2), n(4)),
        half_edges: Vector3::AXES.map(|axis| axis * ratio(1, 2)),
    }];
    let levels = floors.map(|floor| FixedLevel::assemble(&[floor]));
    let read = [&levels[0], &levels[1]].map(NavLevel::new);
    let [first, sixth] = [read[0].on(1), read[1].on(1 << 5)];
    let price = |level: NavLevel<'_>| tile_price(level, &walker(), [0, 0]);
    assert_eq!(price(first), price(sixth));
    assert_ne!(
        price(first).identity,
        price(first.with_solids(&crates)).identity
    );
    let mut ground = Ground::new(walker());
    let tile = TileBuilder::default().build(first.with_solids(&crates), &walker(), [0, 0]);
    ground.put(&[MadeTile::new(&walker(), tile)]);
    let beside = ground.nearest(v(n(4), Number::ZERO, n(4)), [n(2), ratio(1, 2)], |_| true);
    assert!(across(beside.expect("ground").at, v(n(4), n(0), n(4))) > ratio(9, 10));
}

#[test]
fn a_tile_put_in_again_joins_as_it_did() {
    let (mesh, whole) = mesh_and_ground();
    let mut ground = Ground::new(walker());
    for tile in mesh.tiles() {
        ground.put(&[MadeTile::new(&walker(), tile.clone())]);
    }
    let spots = spots(&whole, 20);
    let goal = spots[0];
    let mut trees = [&whole, &ground].map(|ground| Tree::new(ground, goal.poly));
    for (tree, ground) in trees.iter_mut().zip([&whole, &ground]) {
        while tree.grow(ground) {}
    }
    let [a, b] = trees;
    assert_eq!(a.settled(), b.settled());
    for from in spots {
        assert_eq!(
            a.lead(&whole, from, goal.at),
            b.lead(&ground, from, goal.at)
        );
    }
}

/// Follow the lead from one place to another as a game does, which keeps only where its walkers are and
/// finds their polygon again at each step. Gives where he stops short, if he does.
fn stops_short(ground: &Ground, from: Spot, goal: Spot, step: Number) -> Option<Spot> {
    let mut tree = Tree::new(ground, goal.poly);
    assert!(tree.grow_to(ground, from.poly, &mut u32::MAX.clone()));
    let mut left =
        tree.walk(ground, from, goal.at).expect("the way is known") * ratio(11, 10) + n(1);
    let mut at = from;
    while across(at.at, goal.at) > step {
        assert!(tree.grow_to(ground, at.poly, &mut u32::MAX.clone()));
        let lead = tree.lead(ground, at, goal.at).expect("a way");
        let to = lead.corner - at.at;
        let length = across(lead.corner, at.at).max(ratio(1, 1000));
        let to = at.at + v(to.x, n(0), to.z) * (step.min(length) / length);
        let next = ground.slide(at, to).at;
        at = ground
            .nearest(next, [ratio(7, 20), ratio(2, 5)], |_| true)
            .expect("ground underfoot");
        left = left - step;
        if left < n(0) {
            return Some(at);
        }
    }
    None
}

/// Send somebody between random places of a floor, one trip after another, and give where he stopped
/// short and how many trips had a way.
fn lone_trips(ground: &Ground, seed: u64, trips: u64, step: Number) -> (Vec<[Spot; 3]>, u32) {
    let mut short = Vec::new();
    let mut had_a_way = 0;
    for i in 0..trips {
        let [from, goal] = [0, 1].map(|end| {
            let [x, z] = [0, 1].map(|axis| (random(seed, i, end, axis) - ratio(1, 2)) * n(36));
            ground
                .nearest(v(x, n(0), z), [n(3), n(1)], |_| true)
                .expect("ground near every place")
        });
        if ground.island(from.poly) == ground.island(goal.poly) {
            had_a_way += 1;
            short.extend(stops_short(ground, from, goal, step).map(|at| [from, goal, at]));
        }
    }
    (short, had_a_way)
}

/// The stalls stand so that the ground ends on the line between two tiles.
#[test]
fn somebody_who_finds_his_polygon_anew_at_each_step_gets_there_too() {
    let stalls: Vec<_> = (0..12)
        .map(|i| {
            let out = rotate_vector(ratio(i, 12), Vector { x: n(14), y: n(0) });
            let half = v(ratio(3, 2), ratio(6, 5), n(1));
            (v(out.x, half.y, out.y), half)
        })
        .collect();
    let (short, trips) = lone_trips(&floor_with(&stalls), 3, 400, ratio(1, 40));
    assert!(short.is_empty() && trips > 300, "{short:#?} of {trips}");
}

/// Blocks at every angle, so that polygons of all shapes meet, and nobody else about who could push him
/// on. Before a way's length was one that he can walk, one trip in two hundred stopped for ever.
#[test]
fn nobody_stops_short_among_blocks_at_any_angle() {
    let mut trips = 0;
    for seed in 0..12 {
        let mut b = PieceBuilder::default();
        let blocks = (0..60).map(|i| {
            let r = |axis| random(seed, i, 0, axis);
            let place = [r(0), r(1)].map(|at| (at - ratio(1, 2)) * n(40));
            let turn = rotate_vector(r(2), Vector { x: n(1), y: n(0) });
            let half = (r(3) * n(5) + ratio(3, 10)) / n(2);
            let edges = [
                v(turn.x, n(0), turn.y) * half,
                v(n(0), n(1), n(0)),
                v(-turn.y, n(0), turn.x) * ratio(3, 10),
            ];
            b.solid_box(0, v(place[0], n(1), place[1]), edges)
                .expect("a block")
        });
        let blocks: Vec<_> = blocks.collect();
        let ground = floor_under(blocks, b);
        let (short, had_a_way) = lone_trips(&ground, seed + 100, 40, ratio(1, 20));
        assert!(short.is_empty(), "among the blocks of {seed}: {short:#?}");
        trips += had_a_way;
    }
    assert!(trips > 400, "{trips}");
}

/// A flat floor of forty metres with solids on it, by their middle and half their size.
fn floor_with(solids: &[(Vector3, Vector3)]) -> Ground {
    let mut b = PieceBuilder::default();
    let solids = solids
        .iter()
        .map(|&(middle, half)| solid(&mut b, middle - half, middle + half))
        .collect();
    floor_under(solids, b)
}

/// The floor under pieces that a builder has made.
fn floor_under(mut pieces: Vec<Piece>, mut b: PieceBuilder) -> Ground {
    let agent = NavAgent::new(ratio(7, 20), ratio(9, 5), ratio(3, 10), ratio(7, 10), 1)
        .expect("a valid nav agent");
    pieces.push(solid(
        &mut b,
        v(n(-20), n(-1), n(-20)),
        v(n(20), n(0), n(20)),
    ));
    let fixed = FixedLevel::assemble(&pieces);
    let level = NavLevel::new(&fixed);
    let mut builder = TileBuilder::default();
    let tiles: Vec<_> = level_tiles(level, &agent)
        .into_iter()
        .map(|tile| MadeTile::new(&agent, builder.build(level, &agent, tile)))
        .collect();
    let mut ground = Ground::new(agent);
    ground.put(&tiles);
    ground
}

/// Beside a stair the ground is made at the height of the step while his feet are still on the floor.
/// He is on the ground there, and not a little behind himself.
#[test]
fn a_height_climbed_in_one_step_does_not_move_him_across() {
    let steps: Vec<_> = (1..5)
        .map(|i| {
            let half = v(ratio(1, 4), ratio(3 * i, 20), ratio(3, 2));
            (v(ratio(i, 2), half.y, n(0)), half)
        })
        .collect();
    let ground = floor_with(&steps);
    let mut highest = n(0);
    // The first step begins at a quarter of a metre, and the wall of the second keeps him off at 0.4 m.
    for i in 0..20 {
        let at = v(ratio(i, 50), n(0), ratio(8, 5));
        let spot = ground
            .nearest(at, [ratio(7, 20), ratio(2, 5)], |_| true)
            .expect("ground beside the stair");
        assert!(across(spot.at, at) < ratio(1, 50), "{at:?} {spot:?}");
        highest = highest.max(spot.at.y);
    }
    assert!(highest > ratio(1, 10), "{highest:?}");
}

/// The place under the one on a bridge that he is sent to is as straight ahead, and is not his.
#[test]
fn whoever_is_sent_onto_a_bridge_does_not_stop_under_it() {
    let steps = (0..9).map(|i| {
        let half = v(ratio(1, 4), ratio(3 * (i + 1), 20), n(2));
        (v(ratio(i, 2) - n(8), half.y, n(0)), half)
    });
    let deck = (v(n(2), ratio(51, 20), n(0)), v(n(6), ratio(3, 20), n(2)));
    let ground = floor_with(&steps.chain([deck]).collect::<Vec<_>>());
    let on = |x: i32, y: Number, z: i32| {
        ground
            .nearest(v(n(x), y, n(z)), [ratio(1, 10); 2], |_| true)
            .expect("ground")
    };
    let (under, goal) = (on(2, n(0), 5), on(5, ratio(27, 10), 0));
    assert_eq!(ground.island(under.poly), ground.island(goal.poly));
    let mut tree = Tree::new(&ground, goal.poly);
    assert!(tree.grow_to(&ground, under.poly, &mut u32::MAX.clone()));
    let lead = tree.lead(&ground, under, goal.at).expect("a way");
    assert!(lead.corner.x < n(-3), "{lead:?}");
}

/// A doorway of 1.2 m is narrow from both sides and not from beside it, and a wall ends a straight way.
#[test]
fn a_doorway_is_narrow_and_the_square_is_not() {
    let wall = |x: Number| (v(x, ratio(3, 2), n(0)), v(n(4), ratio(3, 2), ratio(1, 4)));
    let ground = floor_with(&[wall(ratio(-23, 5)), wall(ratio(23, 5))]);
    let on = |x: i32, z: i32| {
        ground
            .nearest(
                v(ratio(x, 2), n(0), n(z)),
                [ratio(1, 10), ratio(1, 10)],
                |_| true,
            )
            .expect("ground")
    };
    let through = |from: Spot, goal: Spot| {
        let mut tree = Tree::new(&ground, goal.poly);
        assert!(tree.grow_to(&ground, from.poly, &mut u32::MAX.clone()));
        let lead = tree.lead(&ground, from, goal.at).expect("a way");
        ground.narrows(from, lead, ratio(3, 2))
    };
    for (z, way) in [(2, -1), (-2, 1)] {
        let found = through(on(0, z), on(0, -z)).expect("a doorway ahead");
        assert!(found.z * n(way) > ratio(9, 10), "{found:?}");
        assert_eq!(through(on(0, z), on(8, z)), None);
    }
    assert_eq!(through(on(0, 9), on(0, -9)), None, "still far off");
    let ahead = ground.straight(on(4, 3), v(n(2), n(0), n(-3))).at;
    assert!(
        across(ahead, v(n(2), n(0), ratio(3, 5))) < ratio(1, 5),
        "{ahead:?}"
    );
    let free = ground.straight(on(0, 3), v(n(0), n(0), n(-3))).at;
    assert!(
        across(free, v(n(0), n(0), n(-3))) < ratio(1, 100),
        "{free:?}"
    );
}

/// Two rooms with a door to the south and one to the north, and no other way between them.
#[test]
fn a_gate_that_is_walled_up_turns_a_way_to_the_other_or_ends_it() {
    let (fixed, gates) = (gate_rooms(true, false), room_gates());
    let level = NavLevel::new(&fixed).with_gates(&gates);
    let mesh = NavMesh::build_whole(level, walker(), &mut TileBuilder::default());
    let made = |tile: &thrum_nav::NavTile| MadeTile::new(&walker(), tile.clone());
    let mut open = Ground::new(walker());
    open.put(&mesh.tiles().map(made).collect::<Vec<_>>());
    let at = |ground: &Ground, x: i32| {
        let near = ground.nearest(v(n(x), Number::ZERO, n(6)), [n(1), n(1)], |_| true);
        near.expect("ground")
    };
    let long = |ground: &Ground| {
        let (from, to) = (at(ground, 15), at(ground, 26));
        let mut tree = Tree::new(ground, to.poly);
        tree.grow_to(ground, from.poly, &mut u32::MAX.clone())
            .then(|| tree.walk(ground, from, to.at).expect("a way"))
    };
    let door = open.nearest(v(ratio(41, 2), Number::ZERO, n(6)), [n(1), n(1)], |_| true);
    assert_eq!(door.and_then(|spot| open.gate(spot.poly)), Some(DOOR));
    assert!(long(&open).expect("through the door") < n(12));
    let mut one = [DOOR];
    one.sort_unstable();
    let one = open.walled(&one).expect("a door of it");
    assert!(long(&one).expect("through the other") > n(20));
    let mut both = [DOOR, LOCKED];
    both.sort_unstable();
    let both = open.walled(&both).expect("doors of it");
    assert_eq!(long(&both), None);
    let islands = [15, 26].map(|x| both.island(at(&both, x).poly));
    assert_ne!(islands[0], islands[1]);
    assert!(open.walled(&[999]).is_none());
}
