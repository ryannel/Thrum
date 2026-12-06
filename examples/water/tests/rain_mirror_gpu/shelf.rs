//! A dry shelf cannot lower a mirror plane, even within the same band.
use std::{
    cmp::Ordering,
    sync::{Arc, Mutex},
};
use thrum_water::{
    Optics, Profile, Water,
    wet_ground::{GroundCell, GroundClass, HollowWetness, HollowsGround, WetGround},
};
use thrum_water_model::{Bed, Body, BodyKind, CanopyGrid, Hollows, Map, NO_HOLLOW, Stage};

use super::support::{
    device,
    optics::{Panel, Rig, camera, sun},
};

const POOL: f32 = -0.15;
const FLOOR: f32 = -0.30;
const SHELF: f32 = -0.199;
const CLASS: GroundClass = GroundClass {
    relief: 0.0007,
    steepest: 0.2,
    share: 0.45,
    porosity: 0.35,
    film_roughness: 0.26,
    pattern: thrum_water::wet_ground::ReliefPattern {
        tile: None,
        elevation: [0.0; 2],
    },
};

fn fixture(canopy: CanopyGrid, grade: f32) -> (Map, WetGround) {
    let bed = Bed::new([-3.0, -2.0], 1.0, [7; 2], vec![0.0; 49]).expect("coarse bed");
    let cells: Vec<_> = (0..1600)
        .map(|id| {
            let x = id % 40;
            let (bed, hollow) = match x.cmp(&20) {
                Ordering::Less => (FLOOR, 0),
                Ordering::Equal => (0.02, NO_HOLLOW),
                Ordering::Greater => (SHELF + (x - 22) as f32 * grade, NO_HOLLOW),
            };
            GroundCell {
                bed,
                hollow,
                pit: FLOOR,
                class: 0,
            }
        })
        .collect();
    let hollow = Hollows::new(
        [-2.0, -1.0],
        0.1,
        [40; 2],
        cells.iter().map(|c| f64::from(c.bed)).collect(),
        cells.iter().map(|c| c.hollow).collect(),
        vec![f64::from(POOL)],
    )
    .expect("shelf beside the pool");
    let map = Map::prepare(
        bed,
        vec![Body {
            kind: BodyKind::Hollows(hollow),
            name: "graded shelf".into(),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 1.0,
            gains: [0.0; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 0.0,
            swash_ratio: 0.0,
        },
    )
    .expect("pool map");
    let ground = HollowsGround {
        origin: [-2.0, -1.0],
        spacing: 0.1,
        size: [40; 2],
        cells,
    };
    let wet = WetGround::new(Some(canopy), Some(ground), &[CLASS], 1).expect("film provider");
    (map, wet)
}

#[expect(
    clippy::print_stderr,
    reason = "report the store controls and submitted planes"
)]
pub(super) fn check(gpu: &thrum_test_support::Gpu) {
    for (spacing, size, transmission, edge, grade) in
        [(0.05, 120, 0.0, 0.0, 0.0), (0.1, 60, 0.51, 0.3, 0.002)]
    {
        let canopy = CanopyGrid {
            origin: [-3.0, -2.0],
            cell: spacing,
            size: [size; 2],
            edge_width: edge,
            columns: vec![[[4.0, transmission], [100.0, 1.0]]; size * size],
            ..CanopyGrid::default()
        };
        let (map, mut wet) = fixture(canopy, grade);
        let water = Water::mapped(
            Arc::new(Mutex::new(map)),
            thrum_sea_model::Spectrum::still(),
            Profile {
                omit_waves: true,
                scene_mirror: true,
                optics: Some(Optics::default()),
                ..Profile::default()
            },
        )
        .expect("fixture water");
        let report = water.report();
        let panels = [
            Panel {
                centre: [-1.0, -0.32, 1.0],
                half_size: [1.0, 0.02, 2.0],
                radiant: false,
            },
            Panel {
                centre: [1.05, -0.203, 1.0],
                half_size: [0.95, 0.02, 2.0],
                radiant: false,
            },
            Panel {
                centre: [0.05, -0.14, 1.0],
                half_size: [0.05, 0.16, 2.0],
                radiant: false,
            },
        ];
        let view = camera(
            [-0.08, 0.45, -1.05],
            [0.0, -0.07, 0.95],
            0.86,
            1.0 / 16_000.0,
        );
        let mut rig = Rig::with_scene(
            device(&gpu.fresh_adapter()),
            &view,
            sun(1.0, 0.0),
            &panels,
            None,
            [320, 180],
            |scene| scene.wetness = Some(wet.provider()),
        );
        rig.host
            .set_scene_contribution(Box::new(water))
            .expect("fixture contribution");
        rig.host
            .set_quality_knob("water.mirror_view_count", 1)
            .expect("one view");
        let drought = [[0.0; 2]; 3];
        let open_only = [[CLASS.relief, 0.0], [0.0; 2], [0.0; 2]];
        let soaked = [[CLASS.relief, 0.0]; 3];
        for (stores, expected) in [
            (drought, POOL),
            (open_only, POOL),
            (soaked, if transmission > 0.0 { SHELF } else { POOL }),
            (open_only, POOL),
        ] {
            let fill = HollowWetness {
                level: POOL,
                mark: POOL,
                ..HollowWetness::default()
            };
            assert!(wet.publish(&[CLASS], &[stores], &[fill]));
            drop(rig.scene_colour());
            let draws = report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .expect("submitted mirrors");
            let plane = draws[0].expect("selected plane").level;
            eprintln!(
                "canopy={spacing} transmission={transmission} grade={grade}, stores={stores:?}: Metal plane={plane:.3}"
            );
            assert!(
                (plane - expected).abs() < 1e-5,
                "expected {expected}, got {plane}"
            );
            assert!(draws[1].is_none());
        }
    }
}
