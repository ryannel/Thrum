use thrum_core::profile::Number;
use thrum_sim3d::{Collider, QueryCounts, SweepGap};

use crate::{
    cases::{sphere, v},
    index_cases::{HALF, Probe, n},
    oracle::{build, check_nearest, check_overlap, check_ray, check_sweep},
};

#[test]
fn the_tree_narrows_all_six_queries_at_four_places() {
    let colliders: Vec<_> = (0..10_000)
        .map(|slot| {
            let coordinate = |cell| i32::try_from(cell * 4u32).expect("grid coordinate fits");
            Collider {
                slot,
                shape: sphere(
                    v(
                        coordinate(slot % 10),
                        coordinate(slot / 10 % 10),
                        coordinate(slot / 100),
                    ),
                    HALF,
                ),
            }
        })
        .collect();
    let index = build(&colliders);
    for point in [v(4, 8, 4), v(12, 16, 84), v(20, 24, 188), v(28, 32, 380)] {
        let probe = Probe {
            motion: v(0, 0, 8),
            ..Probe::crowd(point)
        };
        let overlap = check_overlap(&colliders, &index, sphere(point, Number::ONE), None);
        let nearest = check_nearest(&colliders, &index, point, n(6), None);
        let [ray_all, ray_first] = check_ray(&colliders, &index, probe);
        let [sweep_all, sweep_first, _] = check_sweep(
            &colliders,
            &index,
            sphere(point, HALF),
            probe,
            SweepGap::Tolerance,
        );
        for (
            name,
            QueryCounts {
                boxes_examined,
                pair_tests,
            },
        ) in [
            ("overlap", overlap),
            ("nearest", nearest),
            ("ray all", ray_all),
            ("ray first", ray_first),
            ("sweep all", sweep_all),
            ("sweep first", sweep_first),
        ] {
            println!("{point:?} {name}: {boxes_examined} boxes, {pair_tests} pair tests");
            assert!(
                boxes_examined <= 1_000,
                "{name} at {point:?}: {boxes_examined} boxes"
            );
            assert!(
                pair_tests <= 100,
                "{name} at {point:?}: {pair_tests} pair tests"
            );
        }
    }
}
