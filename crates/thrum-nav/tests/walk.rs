//! The ground people walk on: the way a shared tree gives is the way a search for one gives, a step
//! never leaves the ground, and a tile put in again joins as it did.

use thrum_core::profile::{Number, random};
use thrum_nav::{
    Ground, MadeTile, NavAgent, NavLevel, NavMesh, NavSolid, PathOutcome, Spot, TileBuilder, Tree,
    level_tiles, tile_price,
};
use thrum_nav_fixtures::levels::{n, query_ground, ratio, solid, v, walker};
use thrum_sim3d::{FixedLevel, PieceBuilder, Vector3};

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
                shared <= own * ratio(23, 20) + n(1),
                "{shared:?} against {own:?} from {from:?} to {goal:?}"
            );
            walked += 1;
        }
    }
    assert!(walked > 100, "{walked}");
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
            assert!(tree.has(at.poly), "{at:?} left the way");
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
