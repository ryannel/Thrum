use serde_json::{Value, json};
use thrum_sim3d::{
    Collider, ColliderIndex, QueryCounts, RayMode, Shape, SweepGap, SweepMode, Vector3 as V,
};

use super::{ASKERS, N, n, v, warmed};

fn center(slot: i32) -> V {
    v(slot % 25 * 4, slot / 500 * 4, slot / 25 % 20 * 4)
}

fn collider(slot: i32) -> Collider {
    let center = center(slot);
    let half = N::ONE / n(2);
    let shape = match slot % 3 {
        0 => Shape::Sphere {
            center,
            radius: N::ONE,
        },
        1 => Shape::Capsule {
            ends: [center - V::AXES[1], center + V::AXES[1]],
            radius: half,
        },
        _ => Shape::Cuboid {
            center,
            half_edges: [v(1, 0, 0), v(0, 1, 0), v(0, 0, 1)],
        },
    };
    Collider {
        slot: u32::try_from(slot).expect("collider slot"),
        shape,
    }
}

fn batch(size: i32, name: &str, mut query: impl FnMut(V) -> QueryCounts) -> Value {
    let (totals, ms, allocations) = warmed(|| {
        let mut total = QueryCounts::default();
        for i in 0..i32::try_from(ASKERS).expect("asker count") {
            let point = center((i * 137) % size);
            let counts = query(point);
            total.boxes_examined += counts.boxes_examined;
            total.pair_tests += counts.pair_tests;
        }
        total
    });
    json!({"kind": name, "colliders": size, "queries": ASKERS, "ms": ms, "allocations": allocations,
           "boxes_examined": totals.boxes_examined, "pair_tests": totals.pair_tests})
}

pub(super) fn measure(rows: &mut Vec<Value>) {
    for size in [2_000, 5_000, 10_000] {
        let colliders = (0..size).map(collider).collect::<Vec<_>>();
        let mut index = ColliderIndex::default();
        index.build(&colliders).expect("warm build");
        let ((), ms, allocations) = warmed(|| index.build(&colliders).expect("index build"));
        rows.push(
            json!({"kind": "index_build", "colliders": size, "ms": ms, "allocations": allocations}),
        );

        let mut neighbors = Vec::with_capacity(64);
        let mut rays = Vec::with_capacity(16);
        let mut sweeps = Vec::with_capacity(16);
        let volume = |center| Shape::Sphere {
            center,
            radius: n(5),
        };
        rows.push(batch(size, "overlap", |p| {
            index
                .overlap(volume(p), None, &mut neighbors)
                .expect("overlap")
        }));
        rows.push(batch(size, "nearest", |p| {
            index
                .nearest(p, n(6), 8, None, &mut neighbors)
                .expect("nearest")
        }));
        rows.push(batch(size, "ray", |p| {
            index
                .ray(p - v(0, 0, 6), v(0, 0, 14), RayMode::All, None, &mut rays)
                .expect("ray")
        }));
        let seeker = |center| Shape::Sphere {
            center,
            radius: N::ONE / n(2),
        };
        rows.push(batch(size, "sweep", |p| {
            index
                .sweep(
                    seeker(p - v(6, 0, 0)),
                    v(14, 0, 0),
                    SweepGap::Tolerance,
                    SweepMode::All,
                    None,
                    &mut sweeps,
                )
                .expect("sweep")
        }));
    }
}
