//! A group that names other layers gets one merged list for each member, equal to a brute-force
//! search over its own members and those layers' bodies.

use thrum_core::profile::{Number as N, Vector, folded_random};
use thrum_npc::{GatherCounts, Group, Neighbour, NeighbourPass};
use thrum_sim2d::{Circle, CircleIndex};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::support::{executor, n};

/// A layer's bodies: their slots and centres.
type Layer = Vec<(u32, V)>;

/// Places on a coarse lattice with keyed random offsets on some, so equal distances happen
/// within a layer and across layers.
fn places(count: u32, seed: u64, flat: bool) -> Vec<V> {
    (0..count)
        .map(|i| {
            let coordinate = |axis: u32| {
                let lattice = n(i32::try_from((i / 5u32.pow(axis)) % 5).expect("small") * 2);
                let jitter = if i % 3 == 0 {
                    N::ZERO
                } else {
                    folded_random(seed, 0, u128::from(i), axis) * n(2)
                };
                lattice + jitter
            };
            let y = if flat { N::ZERO } else { coordinate(2) };
            V::new(coordinate(0), y, coordinate(1))
        })
        .collect()
}

/// The group's own members, two named layers and one the group does not name. The first named
/// layer repeats some members' centres under the same slots, so equal distances are ordered by
/// layer before slot.
fn layers(flat: bool) -> (Layer, Layer, Layer, Layer) {
    let slot = |i: usize, base: u32| base + u32::try_from(i * 2).expect("small");
    let own: Layer = places(120, 3, flat)
        .into_iter()
        .enumerate()
        .map(|(i, p)| (slot(i, 0), p))
        .collect();
    let mut first: Layer = places(60, 5, flat)
        .into_iter()
        .enumerate()
        .map(|(i, p)| (slot(i, 1), p))
        .collect();
    for (i, entry) in first.iter_mut().enumerate().step_by(4) {
        *entry = own[i];
    }
    first.sort_by_key(|&(slot, _)| slot);
    first.dedup_by_key(|&mut (slot, _)| slot);
    let second: Layer = places(60, 7, flat)
        .into_iter()
        .enumerate()
        .map(|(i, p)| (slot(i, 0), p))
        .collect();
    let unnamed: Layer = places(60, 3, flat)
        .into_iter()
        .enumerate()
        .map(|(i, p)| (slot(i, 50_000), p))
        .collect();
    (own, first, second, unnamed)
}

fn group() -> Group {
    Group {
        radius: n(3),
        count: 9,
    }
}

fn brute(
    me: usize,
    own: &Layer,
    named: &[&Layer],
    square: impl Fn(V, V) -> N + Copy,
) -> Vec<Neighbour> {
    let (slot, centre) = own[me];
    let limit = group().radius * group().radius;
    let mut list: Vec<Neighbour> = std::iter::once(own)
        .chain(named.iter().copied())
        .enumerate()
        .flat_map(|(layer, bodies)| {
            bodies.iter().filter_map(move |&(other, place)| {
                (layer != 0 || other != slot)
                    .then_some(Neighbour {
                        layer: u16::try_from(layer).expect("few layers"),
                        slot: other,
                        distance_squared: N::ZERO,
                    })
                    .map(|mut entry| {
                        entry.distance_squared = square(centre, place);
                        entry
                    })
            })
        })
        .filter(|entry| entry.distance_squared <= limit)
        .collect();
    list.sort_by(|a, b| {
        a.distance_squared
            .partial_cmp(&b.distance_squared)
            .expect("finite")
            .then(a.layer.cmp(&b.layer))
            .then(a.slot.cmp(&b.slot))
    });
    list.truncate(group().count);
    list
}

fn index3(bodies: &Layer) -> ColliderIndex {
    let colliders: Vec<Collider> = bodies
        .iter()
        .map(|&(slot, center)| Collider {
            slot,
            shape: Shape::Sphere {
                center,
                radius: N::ONE / n(2),
            },
        })
        .collect();
    let mut index = ColliderIndex::default();
    index.build(&colliders).expect("index");
    index
}

fn index2(bodies: &Layer) -> CircleIndex {
    let circles: Vec<Circle> = bodies
        .iter()
        .map(|&(slot, centre)| Circle {
            slot,
            centre: Vector {
                x: centre.x,
                y: centre.z,
            },
            radius: N::ONE / n(2),
        })
        .collect();
    let mut index = CircleIndex::new(n(2)).expect("grid");
    index.build(&circles).expect("index");
    index
}

/// What every list must show: equal to the brute-force search, nothing from the unnamed layer,
/// and some equal distances across layers ordered by layer.
fn check_lists(
    pass: &NeighbourPass,
    own: &Layer,
    named: &[&Layer],
    square: impl Fn(V, V) -> N + Copy,
) {
    let mut across = 0;
    for i in 0..own.len() {
        let want = brute(i, own, named, square);
        assert_eq!(pass.list(i), want.as_slice(), "member {i}");
        assert!(
            pass.list(i).iter().all(|entry| entry.slot < 50_000),
            "an unnamed body listed"
        );
        across += want
            .windows(2)
            .filter(|w| w[0].distance_squared == w[1].distance_squared && w[0].layer != w[1].layer)
            .count();
    }
    assert!(across > 0, "the fixture has equal distances across layers");
}

fn three(v: V, w: V) -> N {
    let offset = w - v;
    offset.dot(offset)
}

fn plane(v: V, w: V) -> N {
    let (dx, dz) = (w.x - v.x, w.z - v.z);
    dx * dx + dz * dz
}

#[test]
fn three_d_lists_merge_named_layers_with_one_worker_and_many() {
    let (own, first, second, unnamed) = layers(false);
    let indexes = [
        index3(&own),
        index3(&first),
        index3(&second),
        index3(&unnamed),
    ];
    let _ = &indexes[3];
    let named = [&indexes[1], &indexes[2]];
    let mut answers = vec![];
    for many in [false, true] {
        let mut pass = NeighbourPass::default();
        let counts = pass
            .gather_3d_layers(group(), &indexes[0], &named, &own, executor(many))
            .expect("gather");
        check_lists(&pass, &own, &[&first, &second], three);
        assert_eq!(
            pass.layer_queries(),
            [120, 120, 120],
            "one query for each member to each layer"
        );
        // The counts of work equal the sums of each member's direct queries.
        let mut expected = GatherCounts {
            queries: 360,
            neighbours: 0,
            boxes_examined: Some(0),
            pair_tests: Some(0),
        };
        let mut scratch = vec![];
        for (i, &(slot, centre)) in own.iter().enumerate() {
            expected.neighbours += pass.list(i).len() as u64;
            for (layer, index) in indexes[..3].iter().enumerate() {
                let found = index
                    .nearest(
                        centre,
                        group().radius,
                        group().count,
                        (layer == 0).then_some(slot),
                        &mut scratch,
                    )
                    .expect("direct query");
                expected.boxes_examined = expected
                    .boxes_examined
                    .map(|b| b + found.boxes_examined as u64);
                expected.pair_tests = expected.pair_tests.map(|p| p + found.pair_tests as u64);
            }
        }
        assert_eq!(counts, expected);
        answers.push(
            (0..own.len())
                .map(|i| pass.list(i).to_vec())
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn two_d_lists_merge_named_layers_with_one_worker_and_many() {
    let (own, first, second, unnamed) = layers(true);
    let indexes = [
        index2(&own),
        index2(&first),
        index2(&second),
        index2(&unnamed),
    ];
    let named = [&indexes[1], &indexes[2]];
    let members: Vec<(u32, Vector)> = own
        .iter()
        .map(|&(s, p)| (s, Vector { x: p.x, y: p.z }))
        .collect();
    for many in [false, true] {
        let mut pass = NeighbourPass::default();
        let counts = pass
            .gather_2d_layers(group(), &indexes[0], &named, &members, executor(many))
            .expect("gather");
        check_lists(&pass, &own, &[&first, &second], plane);
        assert_eq!(pass.layer_queries(), [120, 120, 120]);
        let neighbours = (0..own.len()).map(|i| pass.list(i).len() as u64).sum();
        assert_eq!(
            counts,
            GatherCounts {
                queries: 360,
                neighbours,
                boxes_examined: None,
                pair_tests: None,
            }
        );
    }
}

#[test]
fn a_group_naming_no_layer_gets_what_it_got_before() {
    let (own, ..) = layers(false);
    let index = index3(&own);
    let mut before = NeighbourPass::default();
    let mut after = NeighbourPass::default();
    let old = before
        .gather_3d(group(), &index, &own, executor(false))
        .expect("gather");
    let new = after
        .gather_3d_layers(group(), &index, &[], &own, executor(true))
        .expect("gather");
    assert_eq!(old, new);
    assert_eq!(after.layer_queries(), [120]);
    for i in 0..own.len() {
        assert_eq!(before.list(i), after.list(i));
        assert!(after.list(i).iter().all(|entry| entry.layer == 0));
    }
    let members: Vec<(u32, Vector)> = own
        .iter()
        .map(|&(s, p)| (s, Vector { x: p.x, y: p.z }))
        .collect();
    let index = index2(&own);
    let old = before
        .gather_2d(group(), &index, &members, executor(false))
        .expect("gather");
    let new = after
        .gather_2d_layers(group(), &index, &[], &members, executor(true))
        .expect("gather");
    assert_eq!(old, new);
    for i in 0..own.len() {
        assert_eq!(before.list(i), after.list(i));
    }
}
