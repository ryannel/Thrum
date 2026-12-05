//! Optional rain inputs produce only their selected Metal resources and passes.
#[cfg(target_os = "macos")]
mod support;

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Omit {
    None,
    Hollows,
    Bands,
    Fine,
    Wetness,
    Film,
}

thrum_test_support::macos_gpu_test! {
fn omitting_hollows_removes_prepared_work() {
    check_omission("omitting_hollows_removes_prepared_work", Omit::Hollows);
}
}

thrum_test_support::macos_gpu_test! {
fn omitting_rain_bands_removes_prepared_work() {
    check_omission("omitting_rain_bands_removes_prepared_work", Omit::Bands);
}
}

thrum_test_support::macos_gpu_test! {
fn omitting_fine_rings_removes_the_fine_interaction_level() {
    check_omission("omitting_fine_rings_removes_the_fine_interaction_level", Omit::Fine);
}
}

thrum_test_support::macos_gpu_test! {
fn complete_rain_profile_has_fine_interaction_endpoints() {
    check_omission("complete_rain_profile_has_fine_interaction_endpoints", Omit::None);
}
}

thrum_test_support::macos_gpu_test! {
fn omitting_wet_ground_removes_prepared_work() {
    check_omission("omitting_wet_ground_removes_prepared_work", Omit::Wetness);
}
}

thrum_test_support::macos_gpu_test! {
fn omitting_standing_film_removes_its_pass() {
    check_omission("omitting_standing_film_removes_its_pass", Omit::Film);
}
}

#[cfg(target_os = "macos")]
fn check_omission(name: &str, omit: Omit) {
    let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    inspect_profile(&gpu, omit);
}

#[cfg(target_os = "macos")]
fn inspect_profile(gpu: &thrum_test_support::Gpu, omit: Omit) {
    use std::sync::Mutex;
    use support::optics::{Panel, Rig, camera, sun};
    use thrum_sea_model::Spectrum;
    use thrum_water::{Optics, Water};

    let (map, wet) = receiving_ground(omit);
    let mut profile = water_scene::profile(&Spectrum::still());
    profile.omit_waves = matches!(omit, Omit::Bands | Omit::Hollows);
    profile.optics = Some(Optics::default());
    profile.omit_standing_film = omit == Omit::Film;
    profile.interaction = Some(thrum_water::interaction::Limits {
        bodies: 1,
        impulses: 1,
        solves: 1,
    });
    profile.fine_interaction = omit != Omit::Fine;
    let water = Water::mapped(
        std::sync::Arc::new(Mutex::new(map)),
        Spectrum::still(),
        profile,
    )
    .expect("water capability test profile");
    let report = water.report();
    let panels = [
        Panel {
            centre: [-1.0, -0.17, 1.0],
            half_size: [1.0, 0.02, 2.0],
            radiant: false,
        },
        Panel {
            centre: [1.0, -0.02, 1.0],
            half_size: [1.0, 0.02, 2.0],
            radiant: false,
        },
    ];
    let view = camera([0.0, 0.7, -0.8], [0.0, 0.0, 0.9], 0.9, 1.0 / 16_000.0);
    let mut rig = Rig::with_scene(
        support::device(&gpu.fresh_adapter()),
        &view,
        sun(1.0, 0.0),
        &panels,
        None,
        [96, 54],
        |scene| {
            scene.wetness = wet
                .as_ref()
                .map(thrum_water::wet_ground::WetGround::provider);
        },
    );
    rig.host
        .set_scene_contribution(Box::new(water))
        .expect("fixture water");
    let frame = rig.frame();
    let report = report.lock().expect("water report");
    let has = |label| {
        report
            .resources
            .iter()
            .any(|(name, size)| name == label && *size > 0)
    };
    let timings = frame.gpu_pass_ns.as_ref().expect("Metal timing");
    let pass = |label: &str| {
        timings
            .passes()
            .iter()
            .any(|pass| pass.name.ends_with(label))
    };
    assert_eq!(has("water hollows"), omit != Omit::Hollows);
    assert_eq!(
        has("rain bands"),
        !matches!(omit, Omit::Bands | Omit::Hollows)
    );
    assert_eq!(
        pass("rain bands"),
        !matches!(omit, Omit::Bands | Omit::Hollows)
    );
    assert_eq!(
        pass("shore film"),
        wet.is_some() && omit != Omit::Film,
        "{omit:?}"
    );
    let shader = rig.host.scene_shader_source().expect("forward shader");
    assert_eq!(
        shader.contains("fn ground_wetness("),
        wet.is_some(),
        "{omit:?}"
    );
    let interaction_bytes = report
        .resources
        .iter()
        .find(|(name, _)| name == "interaction wave endpoints")
        .expect("ordinary interaction state")
        .1;
    if matches!(omit, Omit::None | Omit::Fine) {
        // The near and far grids each have two endpoints. The fine grid
        // adds two endpoints and an intermediate plane for its substep.
        let planes = if omit == Omit::Fine { 4 } else { 7 };
        assert_eq!(interaction_bytes, planes * 256 * 256 * 8);
    }
}

#[cfg(target_os = "macos")]
fn receiving_ground(
    omit: Omit,
) -> (
    thrum_water_model::Map,
    Option<thrum_water::wet_ground::WetGround>,
) {
    use std::sync::Arc;
    use thrum_water::wet_ground::{
        GroundCell, GroundClass, HollowWetness, HollowsGround, WetGround,
    };
    use thrum_water_model::{
        Bed, Body, BodyKind, Hollows, Map, NO_HOLLOW, OpenSky, RainBands, RainBandsProfile,
        RateHistory, Stage,
    };

    let origin = [-2.0, -1.0];
    let ground: Vec<_> = (0..16)
        .map(|id| {
            let pit = id % 4 < 2;
            GroundCell {
                bed: if pit { -0.15 } else { 0.0 },
                hollow: if pit { 0 } else { NO_HOLLOW },
                pit: -0.15,
                class: 0,
            }
        })
        .collect();
    let kind = if omit == Omit::Hollows {
        BodyKind::Sea
    } else {
        BodyKind::Hollows(
            Hollows::new(
                origin,
                1.0,
                [4, 4],
                ground.iter().map(|cell| f64::from(cell.bed)).collect(),
                ground.iter().map(|cell| cell.hollow).collect(),
                vec![-0.06],
            )
            .expect("fixture hollow"),
        )
    };
    let body = Body {
        kind,
        name: "fixture water".into(),
        level: if omit == Omit::Hollows { -1.0 } else { 0.0 },
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 1.0,
        gains: [0.0; 4],
    };
    let bed = Bed::new([-3.0, -2.0], 1.0, [7, 7], vec![0.0; 49]).expect("fixture bed");
    let mut map = Map::prepare(
        bed,
        vec![body],
        thrum_water_model::Profile {
            margin_height: 0.0,
            swash_ratio: 0.0,
        },
    )
    .expect("fixture map");
    if !matches!(omit, Omit::Bands | Omit::Hollows) {
        let schedule = RainBandsProfile::default();
        let table = thrum_rain_model::RingProfile {
            count: schedule.count,
            ..Default::default()
        }
        .table();
        let mut history = RateHistory::dry(1.0 / 60.0, 60, 62);
        history.rates.fill(10.0 / 3600.0);
        map.set_rain(Some(
            RainBands::new(schedule, Arc::new(table), history, Arc::new(OpenSky))
                .expect("fixture rain"),
        ));
    }
    let wet = (!matches!(omit, Omit::Wetness | Omit::Hollows)).then(|| {
        let classes = [GroundClass {
            relief: 0.0007,
            steepest: 0.2,
            ..GroundClass::default()
        }];
        let mut wet = WetGround::new(
            None,
            Some(HollowsGround {
                origin: [-2.0, -1.0],
                spacing: 1.0,
                size: [4, 4],
                cells: ground,
            }),
            &classes,
            1,
        )
        .expect("fixture wetness");
        let hollow = HollowWetness {
            level: -0.06,
            mark: -0.06,
            ..HollowWetness::default()
        };
        assert!(wet.publish(&classes, &[[[0.0007, 1.0]; 3]], &[hollow]));
        wet
    });
    (map, wet)
}
