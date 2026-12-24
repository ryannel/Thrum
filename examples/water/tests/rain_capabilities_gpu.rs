//! Optional rain inputs produce only their selected Metal resources and passes.
#[cfg(target_os = "macos")]
use crate::support;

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

// Keep each ground receiver attached while the water contributions change.
// A replacement must neither inherit optional passes nor leave them disabled
// after the full profile is restored.
thrum_test_support::macos_gpu_test! {
fn a_wet_receiver_replaces_its_bands_fine_rings_and_film() {
    check_replacement("rain on a wet receiver", &[Omit::None, Omit::Bands, Omit::Fine, Omit::Film, Omit::None]);
}
}

thrum_test_support::macos_gpu_test! {
fn quality_changes_the_impacts_drawn_and_no_physical_rain() {
    let name = "rain_capabilities_gpu::quality_changes_the_impacts_drawn_and_no_physical_rain";
    support::island::with_cooked_island(name, || {
        let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else { return };
        rain_impacts_quality(&gpu);
    });
}
}

thrum_test_support::macos_gpu_test! {
fn a_dry_receiver_restores_the_hollows_without_attaching_film() {
    check_replacement("rain without a wet receiver", &[Omit::Wetness, Omit::Hollows, Omit::Wetness]);
}
}

#[cfg(target_os = "macos")]
fn check_replacement(name: &str, profiles: &[Omit]) {
    use support::optics::{Panel, Rig, camera, sun};
    let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    let (_, wet) = receiving_ground(profiles[0]);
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
    for &omit in profiles {
        inspect_profile(&mut rig, omit, wet.is_some());
    }
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    reason = "report the measured per-tier impact counts"
)]
fn rain_impacts_quality(gpu: &thrum_test_support::Gpu) {
    use std::time::Duration;
    use thrum_water::{RAIN_STREAKS_PASS, RainImpactReport};
    use water_scene::island::{Storm, build_slanted_shelter};
    let Storm {
        game,
        report,
        weather,
        tiles,
        map,
    } = build_slanted_shelter(true).expect("slanted shelter");
    let mut bank = support::Fixture::from_game(gpu, [160, 90], game, report);
    bank.warm_cooked();
    // Fill the flight history once. Submit the same instant at each
    // display quality so a difference in the physical state is a bug.
    bank.frame(1.0);
    for i in 1..150 {
        bank.host
            .advance_without_rendering(Duration::from_millis(1000 + i * 50))
            .expect("commit storm");
    }
    let seconds = 8.5;
    bank.frame(seconds);
    let physical = || {
        let map = map.lock().expect("bank map");
        let rain = map.rain().expect("rain bands");
        let tiles = tiles.lock().expect("wetness stores");
        let t = tiles.history().end().expect("committed weather");
        let data = tiles.encode();
        drop(tiles);
        let query = rain.query(t);
        let waves = [[168.0, 39.8], [168.0, 38.5], [171.0, 28.5]].map(|at| query.sample(at, 0.02));
        (data, waves)
    };
    let start = physical();
    assert!(
        start.1.iter().any(|w| w.height.abs() > 0.0),
        "reference query must see rain"
    );
    let impact_knob = bank
        .host
        .quality_knobs()
        .into_iter()
        .find(|knob| knob.name.ends_with("water.rain_impacts"))
        .expect("coupled storm impacts");
    let prepared = bank
        .host
        .pipeline_creation_count()
        .expect("creation counters");
    let mut counts = [RainImpactReport::default(); 5];
    for level in [3_u32, 0, 1, 2, 4, 3] {
        bank.host
            .set_quality_knob(&impact_knob.name, level)
            .expect("impacts");
        let frame = bank.frame(seconds);
        let timings = frame.gpu_pass_ns.as_ref().expect("Metal timing");
        let passes = timings
            .passes()
            .iter()
            .filter(|pass| pass.name.ends_with(RAIN_STREAKS_PASS))
            .count();
        assert_eq!(passes, usize::from(level != 0));
        let front = weather.front_report().expect("submitted front");
        assert_eq!(front.streaks, 0, "double draw of falling rain");
        assert!(front.rain > 0.0);
        let report = bank.report.lock().expect("bank report");
        let hits = report.rain_impacts.expect("near-field counts");
        assert!(
            report
                .rain_drops
                .is_some_and(|bands| bands.iter().all(|&n| n > 0))
        );
        drop(report);
        if level == 0 {
            assert_eq!(hits, RainImpactReport::default());
        } else {
            assert!(hits.streaks > 0 && hits.splashes > 0 && hits.rings > 0);
        }
        let old = &mut counts[level as usize];
        if old.streaks > 0 {
            assert_eq!(*old, hits, "same quality, same arrivals");
        }
        *old = hits;
        let (stores, waves) = physical();
        assert!(stores == start.0, "quality changed a physical store");
        assert_eq!(waves, start.1, "quality changed physical rain queries");
        assert_eq!(bank.host.pipeline_creation_count(), Some(prepared));
    }
    println!("Metal same storm, Off through Ultra: {counts:?}");
    assert!(
        counts
            .windows(2)
            .all(|pair| pair[0].streaks <= pair[1].streaks)
    );
    assert!(counts[1].rings < counts[4].rings);
}

#[cfg(target_os = "macos")]
fn inspect_profile(rig: &mut support::optics::Rig, omit: Omit, receiver: bool) {
    use std::sync::Mutex;
    use thrum_sea_model::Spectrum;
    use thrum_water::{Optics, Water};
    assert_eq!(receiver, !matches!(omit, Omit::Wetness | Omit::Hollows));
    let (map, _) = receiving_ground(omit);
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
        receiver && omit != Omit::Film,
        "{omit:?}"
    );
    let shader = rig.host.scene_shader_source().expect("forward shader");
    assert_eq!(shader.contains("fn ground_wetness("), receiver, "{omit:?}");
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
