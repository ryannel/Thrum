//! Exercise the prepared rain yard's secondary views on its shipping path.

#[cfg(target_os = "macos")]
mod support;

thrum_test_support::macos_gpu_test! {
fn wet_yard_submits_distinct_mirror_planes() {
    use water_scene::island::{Wind, build_rain_all};
    let Some(gpu) = thrum_test_support::gpu("rain yard mirror planes", Some(wgpu::Backend::Metal)) else {
        return;
    };
    support::island::with_cooked_island("wet_yard_submits_distinct_mirror_planes", || {
        let (game, report, map, _) = build_rain_all(Wind::Calm, true).expect("rain yard");
        let mut yard = support::Fixture::from_game(&gpu, [320, 180], game, report);
        yard.parameters(r#"{"rain.rate":0}"#);
        yard.warm_cooked();
        yard.parameters(r#"{"camera.island":8,"rain.rate":100,"rain.time_scale":600}"#);
        for tick in 1..=16 {
            yard.frame(2.0 + f64::from(tick) / 60.0);
        }
        let planes = yard.report.lock().expect("rain yard report").submitted_mirrors
            .expect("rain yard mirror report");
        let active = planes.iter().flatten().map(|view| view.level).collect::<Vec<_>>();
        let map = map.lock().expect("rain yard map");
        let wet = map.sample([147.2, 66.2]).expect("pothole water");
        assert!(wet.depth > 0.0, "pothole is dry");
        assert_eq!(active.len(), 2, "yard needs both slots: {active:?}");
        assert!((active[0] - active[1]).abs() > 0.05, "{active:?}");
        assert!(active.iter().any(|&plane| (f64::from(plane) - wet.row.level).abs() < 0.05),
            "pothole level {} was served by neither plane {active:?}", wet.row.level);
    });
}
}

#[cfg(target_os = "macos")]
mod oracle {
    use glam::{DVec3, DVec4, Mat4, Vec3};
    use std::sync::{Arc, Mutex};
    use thrum_water::{
        Optics, Profile, Water,
        wet_ground::{GroundCell, GroundClass, HollowWetness, HollowsGround, WetGround},
    };
    use thrum_water_model::{Bed, Body, BodyKind, CanopyGrid, Hollows, Map, NO_HOLLOW, Stage};

    use super::support::optics::{Panel, Rig, camera, sun};

    const LOW: f64 = -0.15;
    const FLOOR: f64 = -0.30;
    const PAVING: f64 = 0.0;
    const EXTENT: [u32; 2] = [640, 360];
    const EYE: [f32; 3] = [-0.08, 0.45, -1.05];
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
    const PANELS: [Panel; 4] = [
        Panel {
            centre: [-1.0, -0.32, 1.0],
            half_size: [1.0, 0.02, 2.0],
            radiant: false,
        },
        Panel {
            centre: [1.0, -0.02, 1.0],
            half_size: [1.0, 0.02, 2.0],
            radiant: false,
        },
        Panel {
            centre: [-0.82, 0.29, 1.0],
            half_size: [0.23, 0.55, 0.18],
            radiant: false,
        },
        Panel {
            centre: [1.02, 0.58, 1.7],
            half_size: [0.80, 0.76, 0.18],
            radiant: false,
        },
    ];

    fn yard(plane: f64) -> (Map, WetGround) {
        yard_with_canopy(plane, None)
    }

    fn yard_with_canopy(plane: f64, canopy: Option<CanopyGrid>) -> (Map, WetGround) {
        let bed = Bed::new([-3.0, -2.0], 1.0, [7, 7], vec![0.0; 49]).expect("yard bed");
        let heights: Vec<_> = (0..1600)
            .map(|id| if id % 40 < 20 { FLOOR } else { PAVING })
            .collect();
        let labels: Vec<_> = (0..1600)
            .map(|id| if id % 40 < 20 { 0 } else { NO_HOLLOW })
            .collect();
        let hollows = Hollows::new(
            [-2.0, -1.0],
            0.1,
            [40; 2],
            heights.clone(),
            labels.clone(),
            vec![plane],
        )
        .expect("pothole bed");
        let map = Map::prepare(
            bed,
            vec![Body {
                kind: BodyKind::Hollows(hollows),
                name: "separate rain heights".into(),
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
        .expect("hollows map");
        #[expect(
            clippy::cast_possible_truncation,
            reason = "exact fixture geometry in GPU metres"
        )]
        let ground = HollowsGround {
            origin: [-2.0, -1.0],
            spacing: 0.1,
            size: [40; 2],
            cells: heights
                .iter()
                .zip(labels)
                .map(|(&bed, hollow)| GroundCell {
                    bed: bed as f32,
                    hollow,
                    pit: FLOOR as f32,
                    class: 0,
                })
                .collect(),
        };
        let mut wet = WetGround::new(canopy, Some(ground), &[CLASS], 1).expect("film provider");
        #[expect(
            clippy::cast_possible_truncation,
            reason = "exact fixture geometry in GPU metres"
        )]
        let row = HollowWetness {
            level: plane as f32,
            mark: plane as f32,
            ..HollowWetness::default()
        };
        assert!(wet.publish(&[CLASS], &[[[0.0007, 1.0]; 3]], &[row]));
        (map, wet)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "axis-aligned fixture levels in GPU metres"
    )]
    pub(super) fn check_sheltered_slot() {
        let Some(gpu) =
            thrum_test_support::gpu("rain yard shelter ranking", Some(wgpu::Backend::Metal))
        else {
            return;
        };
        // The small roof fixture uses an exactly closed column, then a
        // partially transmitting one. On the second rig, the quarter-reach
        // store may actually supply film and compete with the same puddle.
        for (transmission, expected) in [(0.0, LOW as f32), (0.25, 0.0)] {
            let canopy = CanopyGrid {
                origin: [-2.0, -1.0],
                cell: 0.1,
                size: [40; 2],
                columns: vec![[[4.0, transmission], [100.0, 1.0]]; 1600],
                ..CanopyGrid::default()
            };
            let (map, mut wet) = yard_with_canopy(LOW, Some(canopy));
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
            let view = camera(
                [0.45, 0.45, -1.05],
                [0.30, -0.07, 0.95],
                0.86,
                1.0 / 16_000.0,
            );
            let mut rig = Rig::with_scene(
                super::support::device(&gpu.fresh_adapter()),
                &view,
                sun(1.0, 0.0),
                &PANELS,
                None,
                [320, 180],
                |scene| scene.wetness = Some(wet.provider()),
            );
            rig.host
                .set_scene_contribution(Box::new(water))
                .expect("fixture contribution");
            let name = rig
                .host
                .quality_knobs()
                .into_iter()
                .find(|knob| knob.name.ends_with("water.mirror_view_count"))
                .expect("mirror count")
                .name;
            rig.host.set_quality_knob(&name, 1).expect("one view");
            for (stores, plane) in [
                ([[0.0; 2]; 3], LOW as f32),
                ([[0.0007, 1.0], [0.0; 2], [0.0; 2]], LOW as f32),
                ([[0.0007, 1.0]; 3], expected),
            ] {
                assert!(wet.publish(
                    &[CLASS],
                    &[stores],
                    &[HollowWetness {
                        level: LOW as f32,
                        mark: LOW as f32,
                        ..HollowWetness::default()
                    }]
                ));
                drop(rig.scene_colour());
                let submitted = report
                    .lock()
                    .expect("water report")
                    .submitted_mirrors
                    .expect("submitted mirrors");
                assert!(
                    (submitted[0].expect("selected view").level - plane).abs() < 0.001,
                    "transmission {transmission}, stores {stores:?}: {submitted:?}"
                );
                assert!(submitted[1].is_none());
            }
        }
    }

    fn render(
        gpu: &thrum_test_support::Gpu,
        emitter: Option<usize>,
    ) -> (Vec<[f32; 3]>, [Option<f32>; 2]) {
        let (map, wet) = yard(LOW);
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
        .expect("prepared water fixture");
        let report = water.report();
        let mut panels = PANELS;
        if let Some(emitter) = emitter {
            panels[emitter].radiant = true;
        }
        let view = camera(EYE, [0.0, -0.07, 0.95], 0.86, 1.0 / 16_000.0);
        let mut rig = Rig::with_scene(
            super::support::device(&gpu.fresh_adapter()),
            &view,
            sun(1.0, 0.0),
            &panels,
            None,
            EXTENT,
            |scene| scene.wetness = Some(wet.provider()),
        );
        rig.host
            .set_scene_contribution(Box::new(water))
            .expect("mirror water");
        let (_, rgba) = rig.scene_colour();
        let draws = report
            .lock()
            .expect("water report")
            .submitted_mirrors
            .expect("prepared mirrors");
        (rgba, draws.map(|draw| draw.map(|draw| draw.level)))
    }

    // Independent ray-box intersection. The oracle reflects the physical eye ray
    // at the receiving height. It does not use a secondary matrix, sampled depth,
    // the shader's ray correction, or the view selection code.
    fn enter(origin: DVec3, direction: DVec3, panel: Panel, min_y: f64) -> Option<DVec3> {
        let center = Vec3::from_array(panel.centre).as_dvec3();
        let half = Vec3::from_array(panel.half_size).as_dvec3();
        let mut low = center - half;
        low.y = low.y.max(min_y);
        let high = center + half;
        let a = (low - origin) / direction;
        let b = (high - origin) / direction;
        let near = a.min(b).max_element();
        let far = a.max(b).min_element();
        (far >= near && near > 0.0 && high.y >= low.y).then_some(origin + direction * near)
    }

    fn sample_receivers(index: usize, level: f64) -> Vec<(usize, DVec3, DVec3)> {
        let view = camera(EYE, [0.0, -0.07, 0.95], 0.86, 1.0 / 16_000.0);
        let inverse = Mat4::from_cols_array_2d(&view.view_proj_columns())
            .as_dmat4()
            .inverse();
        let eye = Vec3::from_array(EYE).as_dvec3();
        let panel = PANELS[index];
        (2..EXTENT[1] - 2)
            .step_by(2)
            .flat_map(|y| {
                (2..EXTENT[0] - 2).step_by(2).filter_map(move |x| {
                    let clip = DVec4::new(
                        2.0 * (f64::from(x) + 0.5) / f64::from(EXTENT[0]) - 1.0,
                        1.0 - 2.0 * (f64::from(y) + 0.5) / f64::from(EXTENT[1]),
                        1.0,
                        1.0,
                    );
                    let world = inverse * clip;
                    let ray = (world.truncate() / world.w - eye).normalize();
                    if ray.y >= 0.0 {
                        return None;
                    }
                    let t = (level - eye.y) / ray.y;
                    let point = eye + ray * t;
                    if point.x.abs() > 1.90
                        || point.z < -0.95
                        || point.z > 2.95
                        || (point.x < 0.0) != (index == 2)
                        || PANELS[2..].iter().any(|&p| {
                            enter(eye, ray, p, f64::NEG_INFINITY)
                                .is_some_and(|hit| (hit - eye).length() < t)
                        })
                    {
                        return None;
                    }
                    let reflected = DVec3::new(ray.x, -ray.y, ray.z);
                    let hit = enter(point, reflected, panel, f64::NEG_INFINITY)?;
                    let width = f64::from(panel.half_size[0]);
                    // Stay inside the face by a half-resolution mirror texel, and below
                    // the paving cut for the post. These witnesses never see an edge mix.
                    if (hit.x - f64::from(panel.centre[0])).abs() > width - 0.055
                        || hit.y < level + 0.020
                        || hit.y > level + 0.125
                        || (hit.z - f64::from(panel.centre[2] - panel.half_size[2])).abs() > 0.001
                    {
                        return None;
                    }
                    Some(((y * EXTENT[0] + x) as usize, point, reflected))
                })
            })
            .collect()
    }

    #[expect(
        clippy::print_stderr,
        reason = "report the CPU and Metal witness counts"
    )]
    pub(super) fn check(gpu: &thrum_test_support::Gpu) {
        let (control, planes) = render(gpu, None);
        assert!(
            planes
                .iter()
                .flatten()
                .any(|&height| (f64::from(height) - LOW).abs() < 0.001)
        );
        assert!(planes.iter().flatten().any(|height| height.abs() < 0.001));
        for (emitter, level) in [(2, LOW), (3, PAVING)] {
            let rays = sample_receivers(emitter, level);
            assert!(
                rays.len() > 20,
                "not enough rays for panel {emitter}: {}",
                rays.len()
            );
            let (lit, _) = render(gpu, Some(emitter));
            let found = rays
                .iter()
                .filter(|&&(pixel, _, _)| lit[pixel][0] > control[pixel][0] + 0.002)
                .count();
            let recovered_by_mean = rays
                .iter()
                .filter(|&&(_, point, ray)| {
                    enter(point, ray, PANELS[emitter], 0.0).is_some_and(|hit| hit.y < level + 0.125)
                })
                .count();
            eprintln!(
                "Metal geometry panel {emitter}: {found}/{} hits, mean-ground finds {recovered_by_mean}",
                rays.len()
            );
            if emitter == 2 {
                assert_eq!(recovered_by_mean, 0);
                assert_eq!(found, rays.len(), "pothole lost part of the post's foot");
            } else {
                assert!(
                    found * 100 >= 98 * rays.len(),
                    "paving lost more than two percent of wall witnesses"
                );
            }
        }
    }
}

thrum_test_support::macos_gpu_test! {
fn the_lower_mirror_keeps_the_posts_foot_and_the_film_keeps_the_wall() {
    let Some(gpu) = thrum_test_support::gpu("rain mirror geometric oracle", Some(wgpu::Backend::Metal)) else {
        return;
    };
    oracle::check(&gpu);
}
}

thrum_test_support::macos_gpu_test! {
fn sheltered_dry_paving_cannot_take_a_submitted_puddle_slot() {
    oracle::check_sheltered_slot();
}
}

thrum_test_support::macos_gpu_test! {
fn a_ridge_keeps_hidden_water_out_of_the_only_mirror_view() {
    let Some(gpu) = thrum_test_support::gpu("rain mirror occlusion", Some(wgpu::Backend::Metal)) else {
        return;
    };
    visibility::check(&gpu);
}
}

thrum_test_support::macos_gpu_test! {
fn mirror_ranking_uses_the_same_terrain_for_a_puddle_and_a_lake() {
    let Some(gpu) = thrum_test_support::gpu("mixed-body mirror occlusion", Some(wgpu::Backend::Metal)) else {
        return;
    };
    visibility::check_lake(&gpu);
}
}

thrum_test_support::macos_gpu_test! {
fn a_dry_shelf_cannot_set_the_plane_inside_a_served_band() {
    let Some(gpu) = thrum_test_support::gpu("rain dry shelf plane", Some(wgpu::Backend::Metal)) else {
        return;
    };
    shelf::check(&gpu);
}
}

#[cfg(target_os = "macos")]
mod shelf {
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
}

#[cfg(target_os = "macos")]
mod visibility {
    //! An independent screen-area count compared with a submitted Metal slot.
    use glam::{DVec3, DVec4, Mat4, Vec3};
    use std::sync::{Arc, Mutex};
    use thrum_render::synthetic::SyntheticView;
    use thrum_water::{Optics, Profile, Water};
    use thrum_water_model::{Bed, Body, BodyKind, Hollows, Map, NO_HOLLOW, Stage};

    use super::support::{
        device,
        optics::{Panel, Rig, camera, sun},
    };

    const EYE: [f32; 3] = [0.0, 0.45, -1.40];
    const TARGET: [f32; 3] = [0.0, -0.05, 1.3];
    const EXTENT: [u32; 2] = [320, 180];
    const NEAR: f64 = -0.15;
    const FAR: f64 = -0.02;

    fn terrain(x: f64, z: f64, ridge: bool) -> (f64, u32) {
        if (-0.50..0.50).contains(&x) && (-0.30..0.20).contains(&z) {
            (-0.30, 0)
        } else if z >= 1.0 {
            (-0.30, 1)
        } else if ridge && (0.50..0.90).contains(&z) {
            (1.45, NO_HOLLOW)
        } else {
            (0.02, NO_HOLLOW)
        }
    }

    fn pools(ridge: bool, far_wet: bool) -> Map {
        // The finer authored bed alone has the ridge. A flat coarse bed
        // must not let obscured water through the hollows rectangle.
        let bed = Bed::new([-3.0, -2.0], 1.0, [7; 2], vec![-0.3; 49]).expect("coarse bed");
        let (heights, labels) = (0..1600)
            .map(|i| {
                terrain(
                    -1.95 + f64::from(i % 40) * 0.1,
                    -0.95 + f64::from(i / 40) * 0.1,
                    ridge,
                )
            })
            .unzip();
        let hollow = Hollows::new(
            [-2.0, -1.0],
            0.1,
            [40; 2],
            heights,
            labels,
            vec![NEAR, if far_wet { FAR } else { -0.30 }],
        )
        .expect("two pools");
        Map::prepare(
            bed,
            vec![Body {
                kind: BodyKind::Hollows(hollow),
                name: "two pools".into(),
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
        .expect("pool map")
    }

    fn visible_pixels(
        eye: [f32; 3],
        inverse: glam::DMat4,
        top: f32,
        witnesses: impl Fn(usize, DVec3, DVec3) -> bool,
    ) -> [u32; 2] {
        let eye = Vec3::from_array(eye).as_dvec3();
        let mut pixels = [0, 0];
        for y in 0..EXTENT[1] {
            for x in 0..EXTENT[0] {
                let v = inverse
                    * DVec4::new(
                        (2.0 * (f64::from(x) + 0.5) / f64::from(EXTENT[0])) - 1.0,
                        1.0 - 2.0 * (f64::from(y) + 0.5) / f64::from(EXTENT[1]),
                        1.0,
                        1.0,
                    );
                let dir = (v.truncate() / v.w - eye).normalize();
                if dir.y >= 0.0 {
                    continue;
                }
                for (id, level) in [NEAR, FAR].into_iter().enumerate() {
                    let t = (level - eye.y) / dir.y;
                    let p = eye + dir * t;
                    let grade = eye + dir * ((0.02 - eye.y) / dir.y);
                    if !witnesses(id, p, grade) {
                        continue;
                    }
                    let t_lip = (0.50 - eye.z) / dir.z;
                    if dir.z > 0.0 && t_lip < t && (eye + dir * t_lip).y < f64::from(top) {
                        continue;
                    }
                    pixels[id] += 1;
                }
            }
        }
        pixels
    }

    fn submitted_plane(
        gpu: &thrum_test_support::Gpu,
        map: Map,
        view: &SyntheticView,
        top: f32,
    ) -> f64 {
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
        .expect("water fixture");
        let report = water.report();
        let panels = [
            Panel {
                centre: [0.0, -0.32, 1.75],
                half_size: [3.0, 0.02, 2.75],
                radiant: false,
            },
            Panel {
                centre: [0.0, (top - 0.31) * 0.5, 0.7],
                half_size: [3.0, f32::midpoint(top, 0.31), 0.2],
                radiant: false,
            },
        ];
        let mut rig = Rig::with_scene(
            device(&gpu.fresh_adapter()),
            view,
            sun(1.0, 0.0),
            &panels,
            None,
            EXTENT,
            |_| {},
        );
        rig.host
            .set_scene_contribution(Box::new(water))
            .expect("fixture contribution");
        rig.host
            .set_quality_knob("water.mirror_view_count", 1)
            .expect("one view");
        drop(rig.scene_colour());
        let draws = report
            .lock()
            .expect("water report")
            .submitted_mirrors
            .expect("submitted mirrors");
        assert!(draws[1].is_none());
        f64::from(draws[0].expect("selected view").level)
    }

    #[expect(
        clippy::print_stderr,
        reason = "report the independent screen areas and submitted planes"
    )]
    pub(super) fn check(gpu: &thrum_test_support::Gpu) {
        let view = camera(EYE, TARGET, 0.86, 1.0 / 16_000.0);
        let inverse = Mat4::from_cols_array_2d(&view.view_proj_columns())
            .as_dmat4()
            .inverse();
        let mut high_near = None;
        for (ridge, far_wet, expected) in
            [(false, true, FAR), (true, true, NEAR), (true, false, NEAR)]
        {
            let top = if ridge { 1.45 } else { 0.02 };
            let plane = submitted_plane(gpu, pools(ridge, far_wet), &view, top);
            let pixels = visible_pixels(EYE, inverse, top, |id, p, _| {
                if id == 0 {
                    (-0.50..0.50).contains(&p.x) && (-0.30..0.20).contains(&p.z)
                } else {
                    far_wet && p.x.abs() < 2.0 && (1.0..3.0).contains(&p.z)
                }
            });
            eprintln!(
                "ridge={ridge} far_wet={far_wet}, independent areas: {pixels:?}, Metal plane: {plane:.3}"
            );
            if ridge {
                assert!(pixels[0] > 100 && pixels[1] == 0, "{pixels:?}");
                assert_eq!(pixels[0], *high_near.get_or_insert(pixels[0]));
            } else {
                assert!(pixels[1] > pixels[0] && pixels[0] > 100, "{pixels:?}");
            }
            assert!((plane - expected).abs() < 1e-6);
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Ridge {
        None,
        Fine,
        Buried,
    }

    fn lake(ridge: Ridge, far_wet: bool) -> Map {
        // The fine rectangle ends at z=0.9. Only the coarse bed carries
        // the basin, which begins across a dry strip beyond the rectangle.
        let coarse = (0..81 * 81)
            .map(|i| {
                let x = -4.0 + f64::from(i % 81) * 0.1;
                let row = i / 81;
                if x.abs() < 2.1 && (34..=64).contains(&row) {
                    -0.30
                } else if ridge == Ridge::Buried && x.abs() < 1.6 && (26..=27).contains(&row) {
                    1.45
                } else {
                    0.02
                }
            })
            .collect();
        let bed = Bed::new([-4.0, -2.0], 0.1, [81; 2], coarse).expect("coarse basin");
        let (heights, labels) = (0..40 * 19)
            .map(|i| {
                terrain(
                    -1.95 + f64::from(i % 40) * 0.1,
                    -0.95 + f64::from(i / 40) * 0.1,
                    ridge == Ridge::Fine,
                )
            })
            .unzip();
        let hollow = Hollows::new([-2.0, -1.0], 0.1, [40, 19], heights, labels, vec![NEAR])
            .expect("fine yard");
        let body = |kind, name: &str, level| Body {
            kind,
            name: name.into(),
            level,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 1.0,
            gains: [0.0; 4],
        };
        let mut bodies = vec![body(BodyKind::Hollows(hollow), "pothole", 0.0)];
        if far_wet {
            bodies.push(body(BodyKind::Basin { seed: [0.0, 2.0] }, "lake", FAR));
        }
        Map::prepare(
            bed,
            bodies,
            thrum_water_model::Profile {
                margin_height: 0.0,
                swash_ratio: 0.0,
            },
        )
        .expect("mixed-body map")
    }

    #[expect(
        clippy::print_stderr,
        reason = "report Metal plane and independent areas"
    )]
    pub(super) fn check_lake(gpu: &thrum_test_support::Gpu) {
        let eye = [0.0, 1.7, EYE[2]];
        let view = camera(eye, TARGET, 0.86, 1.0 / 16_000.0);
        let inverse = Mat4::from_cols_array_2d(&view.view_proj_columns())
            .as_dmat4()
            .inverse();
        let planes = [
            (Ridge::None, true, FAR),
            (Ridge::Fine, true, NEAR),
            (Ridge::Fine, false, NEAR),
            (Ridge::Buried, true, FAR),
        ].map(|(ridge, far_wet, expected)| {
            let top = if ridge == Ridge::Fine { 1.45 } else { 0.02 };
            let pixels = visible_pixels(eye, inverse, top, |id, p, grade| {
                if id == 0 {
                    [p, grade]
                        .iter()
                        .all(|q| (-0.50..0.50).contains(&q.x) && (-0.30..0.20).contains(&q.z))
                } else {
                    // Count only lake rays well within the seeded floor, away
                    // from bilinear banks. No production map or selector reads.
                    far_wet
                        && [p, grade]
                            .iter()
                            .all(|q| q.x.abs() < 1.9 && (1.5..4.3).contains(&q.z))
                }
            });
            let plane = submitted_plane(
                gpu,
                lake(ridge, far_wet),
                &view,
                top,
            );
            eprintln!(
                "ridge={ridge:?}, lake={far_wet}, independent areas: {pixels:?}, Metal plane: {plane:.3}"
            );
            assert!(pixels[0] > 100, "{pixels:?}");
            if ridge == Ridge::Fine {
                assert_eq!(pixels[1], 0);
            } else {
                assert!(pixels[1] > pixels[0], "{pixels:?}");
            }
            (plane, expected)
        });
        assert!(
            planes
                .iter()
                .all(|(plane, expected)| (plane - expected).abs() < 1e-6),
            "submitted and expected planes, by arm: {planes:?}"
        );
    }
}

thrum_test_support::macos_gpu_test! {
fn opaque_wall_mirror_allocation() {
    let Some(gpu) = thrum_test_support::gpu("opaque wall mirror allocation", Some(wgpu::Backend::Metal)) else {
        return;
    };
    opaque_wall::check(&gpu);
}
}

#[cfg(target_os = "macos")]
#[path = "rain_mirror_gpu/opaque_wall.rs"]
mod opaque_wall;
