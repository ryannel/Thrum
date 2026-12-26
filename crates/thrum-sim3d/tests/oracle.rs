//! An exhaustive visit using only the public pair tests.

use thrum_core::profile::Number;
use thrum_sim3d::{
    Collider, ColliderIndex, IndexedHit, Neighbor, QueryCounts, RayHit, RayMode, Shape, SweepGap,
    SweepHit, SweepMode, Vector3, overlap, ray, sweep,
};

use crate::{
    cases::v,
    index_cases::{CORNER, Crowd, Probe, exact_contacts, n},
};

pub(crate) fn build(colliders: &[Collider]) -> ColliderIndex {
    let mut index = ColliderIndex::default();
    index
        .build(colliders)
        .expect("fixture colliders are admitted");
    index
}

fn center(shape: Shape) -> Vector3 {
    match shape {
        Shape::Sphere { center, .. } | Shape::Cuboid { center, .. } => center,
        Shape::Capsule { ends, .. } => (ends[0] + ends[1]) / n(2),
        Shape::Triangle { .. } | Shape::Hull { .. } => panic!("not a collider of the oracle"),
    }
}

fn neighbors(
    colliders: &[Collider],
    point: Vector3,
    omit: Option<u32>,
    mut accepted: impl FnMut(Shape, Number) -> bool,
) -> Vec<Neighbor> {
    let mut expected = Vec::new();
    for collider in colliders
        .iter()
        .filter(|collider| Some(collider.slot) != omit)
    {
        let delta = center(collider.shape) - point;
        let squared = delta.dot(delta);
        if accepted(collider.shape, squared) {
            expected.push(Neighbor {
                slot: collider.slot,
                distance_squared: squared,
            });
        }
    }
    expected.sort_by(|a, b| {
        a.distance_squared
            .partial_cmp(&b.distance_squared)
            .expect("finite distances")
            .then(a.slot.cmp(&b.slot))
    });
    expected
}

pub(crate) fn check_overlap(
    colliders: &[Collider],
    index: &ColliderIndex,
    shape: Shape,
    omit: Option<u32>,
) -> QueryCounts {
    let expected = neighbors(colliders, center(shape), omit, |other, _| {
        overlap(shape, other).expect("valid overlap")
    });
    let mut found = Vec::new();
    let counts = index
        .overlap(shape, omit, &mut found)
        .expect("valid overlap");
    assert_eq!(found, expected, "overlap of {shape:?}, omitting {omit:?}");
    counts
}

pub(crate) fn check_nearest(
    colliders: &[Collider],
    index: &ColliderIndex,
    point: Vector3,
    radius: Number,
    omit: Option<u32>,
) -> QueryCounts {
    let k = 4;
    let mut expected = neighbors(colliders, point, omit, |_, squared| {
        squared <= radius * radius
    });
    expected.truncate(k);
    let mut found = Vec::new();
    let counts = index
        .nearest(point, radius, k, omit, &mut found)
        .expect("valid nearest");
    assert_eq!(found, expected, "nearest at {point:?}, omitting {omit:?}");
    counts
}

fn contacts<T: Copy>(
    colliders: &[Collider],
    omit: Option<u32>,
    mut contact: impl FnMut(Shape) -> Option<T>,
    fraction: impl Fn(T) -> Number,
) -> Vec<IndexedHit<T>> {
    let mut expected: Vec<_> = colliders
        .iter()
        .filter(|collider| Some(collider.slot) != omit)
        .filter_map(|collider| {
            Some(IndexedHit {
                slot: collider.slot,
                hit: contact(collider.shape)?,
            })
        })
        .collect();
    expected.sort_by(|a, b| {
        fraction(a.hit)
            .partial_cmp(&fraction(b.hit))
            .expect("finite fractions")
            .then(a.slot.cmp(&b.slot))
    });
    expected
}

fn words(fraction: Number, point: Vector3, normal: Vector3, depth: Number) -> [u32; 8] {
    [
        fraction, point.x, point.y, point.z, normal.x, normal.y, normal.z, depth,
    ]
    .map(Number::to_bits)
}

pub(crate) fn check_ray(
    colliders: &[Collider],
    index: &ColliderIndex,
    probe: Probe,
) -> [QueryCounts; 2] {
    let expected = contacts(
        colliders,
        probe.omit,
        |shape| ray(probe.point, probe.motion, shape).expect("valid ray"),
        |hit| hit.fraction,
    );
    let encode = |IndexedHit { slot, hit }: IndexedHit<RayHit>| {
        (slot, words(hit.fraction, hit.point, hit.normal, hit.depth))
    };
    let mut found = Vec::new();
    [RayMode::All, RayMode::First].map(|mode| {
        let counts = index
            .ray(probe.point, probe.motion, mode, probe.omit, &mut found)
            .expect("valid ray");
        let limit = if mode == RayMode::First {
            1
        } else {
            expected.len()
        };
        assert!(
            found
                .iter()
                .copied()
                .map(encode)
                .eq(expected.iter().take(limit).copied().map(encode)),
            "ray {mode:?} at {probe:?}: found {found:?}, expected {expected:?}",
        );
        counts
    })
}

pub(crate) fn check_sweep(
    colliders: &[Collider],
    index: &ColliderIndex,
    shape: Shape,
    probe: Probe,
    gap: SweepGap,
) -> [QueryCounts; 3] {
    let expected = contacts(
        colliders,
        probe.omit,
        |other| sweep(shape, probe.motion, other, gap).expect("valid sweep"),
        |hit| hit.fraction,
    );
    let encode = |IndexedHit { slot, hit }: IndexedHit<SweepHit>| {
        (slot, words(hit.fraction, hit.point, hit.normal, hit.depth))
    };
    let mut found = Vec::new();
    [SweepMode::All, SweepMode::First, SweepMode::FirstAlongPath].map(|mode| {
        let counts = index.sweep(shape, probe.motion, gap, mode, probe.omit, &mut found).expect("valid sweep");
        let limit = match mode {
            SweepMode::All => expected.len(),
            SweepMode::First => 1,
            SweepMode::FirstAlongPath => expected.partition_point(|hit| hit.hit.fraction == Number::ZERO) + 1,
        };
        assert!(
            found.iter().copied().map(encode).eq(expected.iter().take(limit).copied().map(encode)),
            "sweep {gap:?} {mode:?} of {shape:?} at {probe:?}: found {found:?}, expected {expected:?}",
        );
        counts
    })
}

fn all_queries(colliders: &[Collider], index: &ColliderIndex, probe: Probe) {
    check_nearest(colliders, index, probe.point, probe.radius, probe.omit);
    check_ray(colliders, index, probe);
    for shape in (0..3).map(|kind| probe.shape(kind)) {
        check_overlap(colliders, index, shape, probe.omit);
        for gap in [SweepGap::Tolerance, SweepGap::HalfTolerance] {
            check_sweep(colliders, index, shape, probe, gap);
        }
    }
}

fn crowd(layout: Crowd) {
    for offset in [Vector3::ZERO, v(CORNER, CORNER, CORNER)] {
        let colliders = layout.colliders(500, offset);
        all_queries(&colliders, &build(&colliders), Probe::crowd(offset));
    }
}

#[test]
fn spread() {
    crowd(Crowd::Spread);
}

#[test]
fn packed() {
    crowd(Crowd::Packed);
}

#[test]
fn coincident() {
    crowd(Crowd::Coincident);
}

#[test]
fn mixed() {
    let colliders = Crowd::Mixed.colliders(500, Vector3::ZERO);
    let mut positions = std::collections::BTreeSet::new();
    let mut kinds = [0; 3];
    for collider in colliders {
        let point = center(collider.shape);
        positions.insert([point.x, point.y, point.z].map(Number::to_bits));
        match collider.shape {
            Shape::Sphere { .. } => kinds[0] += 1,
            Shape::Capsule { .. } => kinds[1] += 1,
            Shape::Cuboid { .. } => kinds[2] += 1,
            Shape::Triangle { .. } | Shape::Hull { .. } => {
                unreachable!("mixed collider fixture contains three solid shapes")
            }
        }
    }
    assert!(
        positions.len() > 400,
        "the keyed draws must vary between colliders"
    );
    assert!(kinds.into_iter().all(|count| count > 100));
    crowd(Crowd::Mixed);
}

#[test]
fn empty_one_and_two_coincident() {
    for length in 0..=2 {
        let mut colliders = Crowd::Coincident.colliders(length, Vector3::ZERO);
        if let [first, second] = colliders.as_mut_slice() {
            second.shape = first.shape;
        }
        all_queries(&colliders, &build(&colliders), Probe::crowd(Vector3::ZERO));
    }
}

#[test]
fn exactly_touching() {
    for point in [Vector3::ZERO, v(CORNER, CORNER, CORNER)] {
        let colliders = exact_contacts(point);
        let probe = Probe {
            extent: Number::ONE,
            ..Probe::crowd(point)
        };
        for kind in 0..3 {
            assert!(colliders.iter().all(|collider| {
                overlap(probe.shape(kind), collider.shape).expect("valid exact contact")
            }));
        }
        all_queries(&colliders, &build(&colliders), probe);
    }
}

#[test]
fn whole_crowd_and_slot_omitted() {
    let colliders = Crowd::Packed.colliders(500, Vector3::ZERO);
    let index = build(&colliders);
    all_queries(
        &colliders,
        &index,
        Probe {
            extent: n(24),
            radius: n(24),
            ..Probe::crowd(Vector3::ZERO)
        },
    );
    let omitted = Crowd::Mixed.colliders(500, Vector3::ZERO);
    all_queries(
        &omitted,
        &build(&omitted),
        Probe {
            omit: Some(0),
            ..Probe::crowd(Vector3::ZERO)
        },
    );
}

fn three_deep() -> (Vec<Collider>, ColliderIndex, [Probe; 4]) {
    let colliders = Crowd::ThreeDeep.colliders(10_000, Vector3::ZERO);
    let index = build(&colliders);
    let probes = [v(-81, -25, -2), v(-37, -7, 0), v(0, 11, 2), v(63, 23, 0)].map(Probe::crowd);
    (colliders, index, probes)
}

#[test]
fn three_deep_overlaps_nearest_and_rays() {
    let (colliders, index, probes) = three_deep();
    for probe in probes {
        for kind in 0..3 {
            check_overlap(&colliders, &index, probe.shape(kind), probe.omit);
        }
        check_nearest(&colliders, &index, probe.point, probe.radius, probe.omit);
        check_ray(&colliders, &index, probe);
    }
}

fn three_deep_sweeps(kind: i32, gap: SweepGap) {
    let (colliders, index, probes) = three_deep();
    for probe in probes {
        check_sweep(&colliders, &index, probe.shape(kind), probe, gap);
    }
}

#[test]
fn three_deep_sphere_sweeps() {
    three_deep_sweeps(0, SweepGap::Tolerance);
}

#[test]
fn three_deep_sphere_half_gap_sweeps() {
    three_deep_sweeps(0, SweepGap::HalfTolerance);
}

#[test]
fn three_deep_capsule_sweeps() {
    three_deep_sweeps(1, SweepGap::Tolerance);
}

#[test]
fn three_deep_capsule_half_gap_sweeps() {
    three_deep_sweeps(1, SweepGap::HalfTolerance);
}

#[test]
fn three_deep_cuboid_sweeps() {
    three_deep_sweeps(2, SweepGap::Tolerance);
}

#[test]
fn three_deep_cuboid_half_gap_sweeps() {
    three_deep_sweeps(2, SweepGap::HalfTolerance);
}
