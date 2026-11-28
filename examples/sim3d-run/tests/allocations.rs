//! Record allocation counts for warmed index operations.

use std::io::Write;

use thrum_core::profile::Number;
use thrum_sim3d::{Collider, ColliderIndex, RayMode, Shape, SweepGap, SweepMode, Vector3};
use thrum_test_support::{CountingAllocator, allocations};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measured<T>(
    reported: &mut Vec<&'static str>,
    name: &'static str,
    mut operation: impl FnMut() -> T,
) {
    std::hint::black_box(operation());
    let (result, report) = allocations::count(operation);
    std::hint::black_box(result);
    writeln!(
        std::io::stdout().lock(),
        "{name}: {} allocations per warmed call",
        report.count,
    )
    .expect("allocation report");
    reported.push(name);
}

fn v(x: i32, y: i32, z: i32) -> Vector3 {
    Vector3::new(
        Number::from_i32(x),
        Number::from_i32(y),
        Number::from_i32(z),
    )
}

#[test]
fn warmed_calls_at_ten_thousand() {
    let half = Number::literal(0.5);
    let colliders: Vec<_> = (0..10_000)
        .map(|slot| {
            let coordinate = |cell| i32::try_from(cell * 4u32).expect("small fixture coordinate");
            Collider {
                slot,
                shape: Shape::Sphere {
                    center: v(
                        coordinate(slot % 10),
                        coordinate(slot / 10 % 10),
                        coordinate(slot / 100),
                    ),
                    radius: half,
                },
            }
        })
        .collect();
    let mut index = ColliderIndex::default();
    let mut reported = Vec::new();
    measured(&mut reported, "build", || {
        index.build(&colliders).expect("valid build");
    });

    let center = v(8, 12, 112);
    let sphere = Shape::Sphere {
        center,
        radius: Number::ONE,
    };
    let mut neighbors = Vec::new();
    for (name, shape) in [
        ("sphere overlap", sphere),
        (
            "capsule overlap",
            Shape::Capsule {
                ends: [center - v(0, 3, 0), center + v(0, 3, 0)],
                radius: Number::ONE,
            },
        ),
        (
            "cuboid overlap",
            Shape::Cuboid {
                center,
                half_edges: Vector3::AXES,
            },
        ),
    ] {
        measured(&mut reported, name, || {
            index
                .overlap(shape, None, &mut neighbors)
                .expect("valid overlap")
        });
    }
    measured(&mut reported, "nearest k", || {
        index
            .nearest(center, Number::from_i32(6), 4, None, &mut neighbors)
            .expect("valid nearest")
    });
    let motion = v(0, 0, 8);
    let mut rays = Vec::new();
    measured(&mut reported, "ray", || {
        index
            .ray(center, motion, RayMode::All, None, &mut rays)
            .expect("valid ray")
    });
    let mut sweeps = Vec::new();
    measured(&mut reported, "sweep", || {
        index
            .sweep(
                sphere,
                motion,
                SweepGap::Tolerance,
                SweepMode::All,
                None,
                &mut sweeps,
            )
            .expect("valid sweep")
    });

    for required in [
        "build",
        "sphere overlap",
        "capsule overlap",
        "cuboid overlap",
        "nearest k",
        "ray",
        "sweep",
    ] {
        assert!(
            reported.contains(&required),
            "missing allocation report for {required}"
        );
    }
}
