//! Each member's list equals a brute-force search, with one worker and with many.

use thrum_core::profile::{Number as N, Vector, folded_random};
use thrum_npc::{GatherCounts, Group, Neighbour, NeighbourPass};
use thrum_sim2d::{Circle, CircleIndex};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::support::{executor, n, v};

/// Places on a lattice, so many distances are equal and some lie exactly on the radius, with
/// keyed random offsets on some and several bodies sharing one centre.
fn places(count: u32, seed: u64) -> Vec<V> {
    let place = |i: u32| {
        let coordinate = |axis: u32| {
            let lattice = n(i32::try_from((i / 7u32.pow(axis)) % 7).expect("small") * 2);
            let jitter = if i.is_multiple_of(3) {
                N::ZERO
            } else {
                folded_random(seed, 0, u128::from(i), axis) * n(3)
            };
            lattice + jitter
        };
        V::new(coordinate(0), coordinate(1), coordinate(2))
    };
    // Every seventeenth body shares a centre with the body before it.
    (0..count)
        .map(|i| place(if i % 17 == 5 { i - 1 } else { i }))
        .collect()
}

/// Slots that are not positions, to catch a list that names the wrong one.
fn slot(i: usize) -> u32 {
    u32::try_from(i * 3 + 2).expect("small slot")
}

fn brute(
    members: &[(u32, N, N, N)],
    me: usize,
    group: Group,
    square: impl Fn(usize, usize) -> N,
) -> Vec<Neighbour> {
    let limit = group.radius * group.radius;
    let mut list: Vec<Neighbour> = (0..members.len())
        .filter(|&other| other != me)
        .map(|other| Neighbour {
            layer: 0,
            slot: members[other].0,
            distance_squared: square(me, other),
        })
        .filter(|entry| entry.distance_squared <= limit)
        .collect();
    list.sort_by(|a, b| {
        a.distance_squared
            .partial_cmp(&b.distance_squared)
            .expect("finite")
            .then(a.slot.cmp(&b.slot))
    });
    list.truncate(group.count);
    list
}

fn group() -> Group {
    Group {
        radius: n(4),
        count: 7,
    }
}

#[test]
fn three_d_lists_equal_a_brute_force_search_with_one_worker_and_many() {
    let mut points = places(297, 11);
    // A far trio: one neighbour exactly on the radius and one just beyond it.
    let beyond = n(4) + N::ONE / n(1 << 18);
    points.extend([
        v(40, 40, 40),
        v(44, 40, 40),
        V::new(n(40), n(40), n(40) + beyond),
    ]);
    let members: Vec<(u32, V)> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| (slot(i), p))
        .collect();
    let radius = N::ONE / n(2);
    let colliders: Vec<Collider> = members
        .iter()
        .map(|&(slot, center)| Collider {
            slot,
            shape: Shape::Sphere { center, radius },
        })
        .collect();
    let mut index = ColliderIndex::default();
    index.build(&colliders).expect("index");
    let words: Vec<(u32, N, N, N)> = members.iter().map(|&(s, p)| (s, p.x, p.y, p.z)).collect();
    let square = |a: usize, b: usize| {
        let offset = points[b] - points[a];
        offset.dot(offset)
    };

    let mut serial = NeighbourPass::default();
    let one = serial
        .gather_3d(group(), &index, &members, executor(false))
        .expect("serial gather");
    let mut parallel = NeighbourPass::default();
    let many = parallel
        .gather_3d(group(), &index, &members, executor(true))
        .expect("parallel gather");

    let mut expected = GatherCounts {
        queries: 0,
        neighbours: 0,
        boxes_examined: Some(0),
        pair_tests: Some(0),
    };
    let mut ties = 0;
    let mut cut = 0;
    let mut on_radius = 0;
    let mut scratch = Vec::new();
    for (i, &(slot, centre)) in members.iter().enumerate() {
        let want = brute(&words, i, group(), square);
        assert_eq!(
            serial.list(i),
            want.as_slice(),
            "member {i} with one worker"
        );
        assert_eq!(
            parallel.list(i),
            want.as_slice(),
            "member {i} with many workers"
        );
        ties += want
            .windows(2)
            .filter(|w| w[0].distance_squared == w[1].distance_squared)
            .count();
        let all = brute(
            &words,
            i,
            Group {
                count: usize::MAX,
                ..group()
            },
            square,
        );
        cut += usize::from(all.len() > want.len());
        on_radius += want
            .iter()
            .filter(|e| e.distance_squared == group().radius * group().radius)
            .count();
        let counts = index
            .nearest(
                centre,
                group().radius,
                group().count,
                Some(slot),
                &mut scratch,
            )
            .expect("direct query");
        expected.queries += 1;
        expected.neighbours += want.len() as u64;
        expected.boxes_examined = expected
            .boxes_examined
            .map(|b| b + counts.boxes_examined as u64);
        expected.pair_tests = expected.pair_tests.map(|p| p + counts.pair_tests as u64);
    }
    assert_eq!(one, expected);
    assert_eq!(many, expected);
    assert_eq!(one.queries, 300, "one query for each member");
    assert!(one.neighbours > 0 && one.boxes_examined > Some(0) && one.pair_tests > Some(0));
    assert!(ties > 0, "the fixture has equal distances ordered by slot");
    assert!(cut > 0, "the fixture has lists cut to the count");
    assert!(
        on_radius > 0,
        "the fixture has neighbours exactly on the radius"
    );
}

#[test]
fn two_d_lists_equal_a_brute_force_search_and_leave_the_member_out() {
    let points = places(300, 23);
    let members: Vec<(u32, Vector)> = points
        .iter()
        .enumerate()
        .map(|(i, p)| (slot(i), Vector { x: p.x, y: p.z }))
        .collect();
    let circles: Vec<Circle> = members
        .iter()
        .map(|&(slot, centre)| Circle {
            slot,
            centre,
            radius: N::ONE / n(2),
        })
        .collect();
    let mut index = CircleIndex::new(n(4)).expect("grid");
    index.build(&circles).expect("index");
    let words: Vec<(u32, N, N, N)> = members
        .iter()
        .map(|&(s, p)| (s, p.x, p.y, N::ZERO))
        .collect();
    let square = |a: usize, b: usize| {
        let dx = members[a].1.x - members[b].1.x;
        let dy = members[a].1.y - members[b].1.y;
        dx * dx + dy * dy
    };

    let mut serial = NeighbourPass::default();
    let one = serial
        .gather_2d(group(), &index, &members, executor(false))
        .expect("serial gather");
    let mut parallel = NeighbourPass::default();
    let many = parallel
        .gather_2d(group(), &index, &members, executor(true))
        .expect("parallel gather");
    let mut neighbours = 0;
    let mut shared = 0;
    for (i, member) in members.iter().enumerate() {
        let want = brute(&words, i, group(), square);
        assert_eq!(
            serial.list(i),
            want.as_slice(),
            "member {i} with one worker"
        );
        assert_eq!(
            parallel.list(i),
            want.as_slice(),
            "member {i} with many workers"
        );
        assert!(want.iter().all(|entry| entry.slot != member.0));
        shared += usize::from(want.first().is_some_and(|e| e.distance_squared == N::ZERO));
        neighbours += want.len() as u64;
    }
    assert!(shared > 0, "the fixture has bodies sharing a centre");
    let expected = GatherCounts {
        queries: 300,
        neighbours,
        boxes_examined: None,
        pair_tests: None,
    };
    assert_eq!(
        one, expected,
        "SIM-2D's index returns no counts, so none are claimed"
    );
    assert_eq!(many, expected);
}

#[test]
fn a_member_is_left_out_even_behind_lower_slots_on_its_centre() {
    // Three bodies share one centre: the member with the highest slot still gets the other two.
    let members: Vec<(u32, Vector)> = [1, 2, 3, 9]
        .into_iter()
        .map(|slot| {
            let x = if slot == 9 { n(1) } else { N::ZERO };
            (slot, Vector { x, y: N::ZERO })
        })
        .collect();
    let circles: Vec<Circle> = members
        .iter()
        .map(|&(slot, centre)| Circle {
            slot,
            centre,
            radius: N::ZERO,
        })
        .collect();
    let mut index = CircleIndex::new(n(2)).expect("grid");
    index.build(&circles).expect("index");
    let mut pass = NeighbourPass::default();
    let counts = pass
        .gather_2d(
            Group {
                radius: n(2),
                count: 2,
            },
            &index,
            &members,
            executor(false),
        )
        .expect("gather");
    let slots = |i: usize| pass.list(i).iter().map(|e| e.slot).collect::<Vec<_>>();
    assert_eq!(slots(0), [2, 3]);
    assert_eq!(slots(1), [1, 3]);
    assert_eq!(slots(2), [1, 2]);
    assert_eq!(slots(3), [1, 2]);
    assert_eq!(counts.queries, 4);
    assert_eq!(counts.neighbours, 8);
}

#[test]
fn a_negative_radius_is_refused() {
    let mut pass = NeighbourPass::default();
    let index = ColliderIndex::default();
    let refused = pass.gather_3d(
        Group {
            radius: -N::ONE,
            count: 1,
        },
        &index,
        &[(0, V::ZERO)],
        executor(false),
    );
    assert_eq!(refused, Err(thrum_npc::NpcError::GroupRadius));
}
