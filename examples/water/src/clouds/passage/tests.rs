use super::Passage;
use thrum_cloud_model::{Condensate, FrontFrame};

fn at(name: &str) -> FrontFrame {
    let (source, state) = name.parse::<Passage>().unwrap().weather().unwrap();
    source.frame(&state)
}

#[test]
fn the_passage_is_unambiguous_and_the_walk_runs_in_real_time() {
    for s in [
        "",
        "storm",
        "tower.at3001",
        "tower.quarter.pair",
        "tower.quarter.rate2",
        "mist.quarter",
        "squall.walk.rate60",
        "tower.rate0",
        "squall.at300.at301",
        "tower.seed7.seed3",
        "tower.rate61",
        "tower.walk.walk",
        "tower.layers",
        "winds.rough",
        "veil.rough.rough",
        "ridge.layers.layers",
        "drift.broken",
        "crossing.pair.broken.broken",
        "hollow.broken.broken",
    ] {
        assert!(s.parse::<Passage>().is_err(), "{s}");
    }
    let quarter = "tower.quarter.at1450".parse::<Passage>().unwrap();
    let pair = "tower.pair.at1450".parse::<Passage>().unwrap();
    assert!(quarter.quartering() && quarter.paired_launches() && quarter.following());
    assert_eq!(quarter.forcing().parameters, pair.forcing().parameters);
    assert_eq!(quarter.forcing().station, pair.forcing().station);
    let take = "tower.solar.seed1.walk.at901".parse::<Passage>().unwrap();
    assert_eq!(take.forcing().parameters.time_scale, 1.0);
    assert_eq!(take.forcing().seed, 1);
    assert_eq!(take.start(), 901);
    assert_eq!(at("squall.at1400"), at("squall.walk.solar.at1400"));
    assert_ne!(at("squall.at1400"), at("squall.seed39.at1400"));
}

#[test]
fn the_launch_observer_moves_through_the_lake_storm_at_real_speed() {
    let take = "tower.pair.at1450".parse::<Passage>().unwrap();
    assert!("tower.pair.rate60".parse::<Passage>().is_err());
    assert_eq!(take.forcing().parameters.time_scale, 1.);
    let (source, mut state) = take.weather().unwrap();
    let mut trail = take.survey().unwrap();
    let start = trail.sky(0, 0.).camera.position;
    for tick in 0..=960 {
        if tick > 0 {
            trail.step(&mut state, tick, 0.016_666_667).unwrap();
        }
        if tick % 60 == 0 {
            let eye = trail.sky(tick, 0.).camera.position;
            let air = source.frame(&state);
            assert!(air.concentrations(eye.map(f64::from)).unwrap()[2] > 0.);
        }
    }
    assert!(start[2] - trail.sky(960, 0.).camera.position[2] > 40.);
}

#[test]
fn the_crossing_keeps_the_same_lake_and_only_withholds_the_air_disturbance() {
    use crate::shore::{Site, weather_walk};
    use thrum_cloud_model::AirMotion;
    let [take, control] = ["crossing", "crossing.control"].map(|v| v.parse::<Passage>().unwrap());
    assert_eq!(take.forcing(), control.forcing());
    assert_eq!(take.forcing().parameters.time_scale, 1.);
    for invalid in ["crossing.walk", "crossing.at2", "crossing.rate2"] {
        assert!(invalid.parse::<Passage>().is_err(), "{invalid}");
    }
    let (_, mut state) = take.weather().unwrap();
    let (_, mut undisturbed) = control.weather().unwrap();
    let surface = take.mist_ground().unwrap();
    let mut scene = weather_walk(Site::Lake, take).unwrap();
    let lake = scene.survey.map.lock().unwrap();
    let boat = scene.launch.as_mut().unwrap();
    let dt = 1. / 60.;
    let start = boat.step(0, dt, &lake)[0].unwrap();
    assert_eq!(start.from, start.to);
    assert!(start.radius > 0.9 && start.radius < 1.);
    let mut last = start;
    let mut first: Option<AirMotion> = None;
    for tick in 1..=600 {
        let swept = boat.step(tick, dt, &lake)[0].unwrap();
        assert_eq!(last.to, swept.from);
        assert!((swept.to[2] - swept.from[2]).abs() < 0.15);
        assert!(swept.to[1] > 0. && swept.to[1] < 2.);
        last = swept;
        first.get_or_insert(swept);
        for (case, model) in [(take, &mut state), (control, &mut undisturbed)] {
            case.advance_mist(model, &surface, tick, dt, Some(swept), None)
                .unwrap();
        }
    }
    assert!(last.to[2] < -15., "{last:?}");
    assert!(state.air_wakes().len() > 0);
    assert_eq!(state.displaced_air_wakes(), 0);
    assert_eq!(undisturbed.air_wakes().len(), 0);
    assert_eq!(state.ground(), undisturbed.ground());
    assert_eq!(state.travel(), undisturbed.travel());
    assert_eq!([Some(start), None], boat.step(0, dt, &lake));
    assert_eq!([first, None], boat.step(1, dt, &lake));
}

#[test]
fn the_second_launch_crosses_a_drifting_wake_after_the_lead_turns() {
    use crate::shore::{Site, weather_walk};
    use glam::DVec2;
    let take = "crossing.pair".parse::<Passage>().unwrap();
    let over = "crossing.pair.broken".parse::<Passage>().unwrap();
    let mut forcing = over.forcing();
    assert!(forcing.middle.take().is_some());
    forcing.parameters.coverage = take.forcing().parameters.coverage;
    assert_eq!(forcing, take.forcing());
    assert!(over.paired_launches());
    let control = "crossing.pair.control".parse::<Passage>().unwrap();
    let (_, mut state) = take.weather().unwrap();
    let (_, mut quiet) = control.weather().unwrap();
    let ground = take.mist_ground().unwrap();
    let mut scene = weather_walk(Site::Lake, take).unwrap();
    let lake = scene.survey.map.lock().unwrap();
    let launch = scene.launch.as_mut().unwrap();
    let dt = std::time::Duration::from_nanos(16_666_667).as_secs_f64();
    let start = launch.step(0, dt, &lake);
    let horiz = |[x, _, z]: [f64; 3]| DVec2::new(x, z);
    let mut track = Vec::new();
    let mut crossed = false;
    let mut peak = 0;
    let survey = take.survey().unwrap();
    let (config, field) = survey.mist().unwrap();
    let mut undisturbed = 0.;
    let mut stirred = 0.;
    for tick in 1..=960 {
        let sweeps = launch.step(tick, dt, &lake);
        let [a, b] = sweeps.map(Option::unwrap);
        assert_ne!(a.id, b.id);
        for (case, model) in [(take, &mut state), (control, &mut quiet)] {
            case.advance_mist(model, &ground, tick, dt, [a, b], None)
                .unwrap();
        }
        let (lead, second) = (horiz(a.to), horiz(b.to));
        assert!(lead.distance(second) > 5.5, "two hulls at tick {tick}");
        let travel = DVec2::from_array(state.travel());
        // Require an encounter with air left behind at least a second
        // earlier. Test in the moving air frame, allowing for wind.
        for point in track.iter().rev().skip(60).take(120) {
            crossed |= (second - travel).distance(*point) < 0.15;
        }
        // After the turn, sample a two-second strip of the drifting trail
        // at cabin height. The streak should open where the first launch
        // passed, even though the second hull has moved on.
        if (450..=540).contains(&tick) && tick % 10 == 0 {
            for p in track.iter().rev().skip(60).take(120).step_by(6) {
                let at = *p + travel;
                let density = |s| {
                    config.fog.density(
                        &config.surface,
                        field,
                        [at.x, a.to[1], at.y],
                        s,
                        thrum_cloud_model::Density::Full,
                    )
                };
                undisturbed += density(&quiet);
                stirred += density(&state);
            }
        }
        track.push(lead - travel);
        peak = peak.max(state.air_wakes().len());
        assert_eq!(quiet.air_wakes().len(), 0);
        if tick == 600 {
            assert!(lead.x > 35. && lead.y.abs() < 5.);
            assert!(second.y < -13. && (second.x - 14.).abs() < 0.5);
            assert!(crossed);
        }
    }
    assert!(peak > 60);
    assert!(
        undisturbed > 0. && stirred < 0.8 * undisturbed,
        "{stirred} vs {undisturbed}"
    );
    assert_eq!(state.displaced_air_wakes(), 0);
    assert_eq!(state.ground(), quiet.ground());
    assert_eq!(start, launch.step(0, dt, &lake));
}

#[test]
fn the_launch_camera_uses_the_same_sweep_and_display_phase_in_both_runs() {
    for case in [
        "mist.follow",
        "drift.follow",
        "crossing.follow.walk",
        "crossing.across.follow",
        "crossing.follow.rate2",
        "crossing.follow.follow",
        "crossing.follow.pair",
        "crossing.pair.walk",
        "crossing.pair.pair",
        "mist.pair",
    ] {
        assert!(case.parse::<Passage>().is_err(), "{case}");
    }
    let mut trials = ["crossing.follow", "crossing.follow.control"].map(|name| {
        let take = name.parse::<Passage>().unwrap();
        let (_, weather) = take.weather().unwrap();
        (take.survey().unwrap(), weather)
    });
    let dt = std::time::Duration::from_nanos(16_666_667).as_secs_f64();
    let eye = |tick, alpha, survey: &super::Survey| {
        glam::Vec3::from_array(survey.sky(tick, alpha).camera.position)
    };
    let start = eye(0, 0., &trials[0].0);
    let mut previous = start;
    for tick in 1..=600 {
        for (view, weather) in &mut trials {
            view.step(weather, tick, dt).unwrap();
        }
        let [(view, _), (still, _)] = &trials;
        let front = eye(tick, 1., view);
        let middle = eye(tick, 0.5, view);
        assert!(previous.distance(eye(tick, 0., view)) < 1e-5);
        assert!(front.distance(previous) < 0.15);
        assert!(previous.lerp(front, 0.5).distance(middle) < 0.001);
        assert_eq!(view.sky(tick, 0.5), still.sky(tick, 0.5));
        previous = front;
    }
    assert!(start.z - previous.z > 36.);
    assert!(start.z - previous.z < 44.);
    assert!(trials[0].1.air_wakes().len() > 0);
    assert_eq!(trials[1].1.air_wakes().len(), 0);
}

#[test]
fn the_lake_and_hollow_do_not_need_a_fog_timeline() {
    let at = |name: &str| name.parse::<Passage>().unwrap().weather().unwrap().1;
    let mist = |name: &str| at(name).ground().surface_air(0).unwrap().liquid_water;
    assert_eq!(mist("mist"), 0.);
    assert!(mist("mist.at60") > 0.0001);
    assert_eq!(mist("mist.at300.control"), 0.);
    assert_eq!(mist("hollow"), 0.);
    assert!(mist("hollow.at7200") > 0.);
    assert!(mist("hollow.at43200") > mist("hollow.at7200"));
    assert_eq!(mist("hollow.at43200.control"), 0.);
    assert_eq!(mist("hollow.at54000"), 0.);
    // Seek and playback use the same local water, wind and Sun.
    for (path, dest, n) in [
        ("mist", "mist.at300", 2250),
        ("hollow.at43200", "hollow.at47000", 3800),
    ] {
        let take = path.parse::<Passage>().unwrap();
        let mut playback = at(path);
        let ground = take.mist_ground().unwrap();
        for tick in 1..=n {
            take.advance_mist(&mut playback, &ground, tick, 1. / 60., None, None)
                .unwrap();
        }
        let seek = at(dest);
        assert!((playback.ground().amount(0, true) - seek.ground().amount(0, true)).abs() < 1e-7);
        assert!(
            (ground.turnover(0, &playback).unwrap() - ground.turnover(0, &seek).unwrap()).abs()
                < 1e-5
        );
    }
}

#[test]
fn a_change_of_wind_advects_both_trials_but_only_the_drier_air_clears_the_lake() {
    for case in ["drift.rate2", "drift.at2", "drift.walk"] {
        assert!(case.parse::<Passage>().is_err(), "{case}");
    }
    let mut trials = ["drift", "drift.control"].map(|name| {
        let take = name.parse::<Passage>().unwrap();
        let (_, mut weather) = take.weather().unwrap();
        let mut view = take.survey().unwrap();
        assert!(view.step(&mut weather, 1, 1. / 30.).is_err());
        assert_eq!(weather.tick(), 0);
        (view, weather)
    });
    let f = "drift".parse::<Passage>().unwrap().forcing();
    let change = f.change.unwrap();
    let step = std::time::Duration::from_nanos(16_666_667).as_secs_f64();
    let suspended = |s: &thrum_cloud_model::State| s.ground().surface_air(0).unwrap().liquid_water;
    let stations = |s: &thrum_cloud_model::State| {
        [15., 32., 55.].map(|x| s.ground().envelope_at(0, true, [x, 0.])[1])
    };
    let mut cleared = [None; 3];
    for tick in 1..=2760_u64 {
        for (trajectory, sky) in &mut trials {
            trajectory.step(sky, tick, step).unwrap();
        }
        let [(_, dry), (_, damp)] = &trials;
        let elapsed = tick.saturating_sub(change.tick) as f64 * step;
        let remaining = (-elapsed / change.response).exp();
        for (i, u) in dry.parameters().wind.into_iter().enumerate() {
            let expected = f.parameters.wind[i] * remaining + change.wind[i] * (1. - remaining);
            assert!((u - expected).abs() < 1e-12, "wind {i} on {tick}");
        }
        assert_eq!(dry.travel(), damp.travel());
        if tick <= change.tick {
            assert_eq!(dry.ground(), damp.ground());
        }
        assert!(suspended(damp) > 0.);
        let local = stations(dry);
        if tick == change.tick + 60 {
            assert!(local.iter().all(|v| *v > 0.));
        }
        if tick > change.tick {
            for (record, v) in cleared.iter_mut().zip(local) {
                if v == 0. {
                    record.get_or_insert(tick);
                }
            }
        }
        if tick >= change.tick + 900 {
            assert!(suspended(dry) < suspended(damp));
        }
        if tick >= change.tick + 1980 {
            assert_eq!(suspended(dry), 0.);
            assert!(stations(damp).iter().all(|&v| v > 0.));
        }
    }
    let [near, middle, far] = cleared.map(Option::unwrap);
    assert!(
        near > change.tick + 300 && near + 120 < middle && middle + 240 < far,
        "{cleared:?}"
    );
    let elapsed = (far - near) as f64 * step;
    assert!(
        (change.wind[0] * elapsed - 40.).abs() < 8.,
        "40 m transit took {elapsed} s"
    );
}

#[test]
fn the_other_bank_keeps_solar_time_and_only_extra_humidity_brings_forward_condensation() {
    for name in [
        "hollow.damp.damp",
        "mist.damp",
        "drift.across.walk",
        "hollow.across.walk",
    ] {
        assert!(name.parse::<Passage>().is_err(), "{name}");
    }
    let [base, across, damp] = [
        "hollow.at3000",
        "hollow.across.at3000",
        "hollow.damp.at3000",
    ]
    .map(|name| name.parse::<Passage>().unwrap());
    assert_eq!(base.forcing(), across.forcing());
    let [a, b] = [base, across].map(|take| take.survey().unwrap().sky(0, 0.));
    assert_ne!(a.camera.position, b.camera.position);
    assert_eq!(a.sun_elevation_degrees, b.sun_elevation_degrees);
    assert_eq!(a.sun_azimuth_degrees, b.sun_azimuth_degrees);
    let measure = |take: Passage| {
        take.weather()
            .unwrap()
            .1
            .ground()
            .surface_air(0)
            .unwrap()
            .liquid_water
    };
    assert_eq!(measure(base), 0.);
    assert!(measure(damp) > 0.);
}

#[test]
fn walking_stirs_air_while_a_stationary_camera_leaves_it_alone() {
    for case in ["mist.at300", "hollow.at47000"] {
        let mut states = Vec::new();
        for mode in [".rate1", ".walk"] {
            let take = format!("{case}{mode}").parse::<Passage>().unwrap();
            let (_, mut state) = take.weather().unwrap();
            let mut view = take.survey().unwrap();
            let t = 1. / 60.;
            for tick in 1..=480 {
                view.step(&mut state, tick, t).unwrap();
            }
            assert_eq!(state.displaced_air_wakes(), 0);
            assert_eq!(state.air_wakes().len() > 0, take.walking());
            states.push(state);
        }
        assert_eq!(states[0].ground(), states[1].ground());
        assert_eq!(states[0].travel(), states[1].travel());
    }
}

#[test]
fn the_cap_alone_arrests_development_and_the_upper_ice_outlives_the_shower() {
    let take = |name: &str| name.parse::<Passage>().unwrap().forcing();
    let mut storm = take("tower");
    let low = take("tower.control");
    assert!(storm.air.cap > low.air.cap);
    storm.air.cap = low.air.cap;
    assert_eq!(storm, low);
    let phases = |name| {
        let frame = at(name);
        [Condensate::Cloud, Condensate::Rain, Condensate::Ice].map(|phase| {
            frame
                .parcels()
                .iter()
                .any(|p| p.phase == phase && p.concentration > 0.03)
        })
    };
    assert_eq!(phases("tower"), [false; 3]);
    assert_eq!(phases("tower.at450"), [true, false, false]);
    // Follow this feeder from its first condensation. No broad
    // saturated shelf should precede the updraft. The available
    // inflow bounds each root until the initial column fills.
    let pool = storm.pool.unwrap();
    let speed = (9.81 * pool.depth * pool.deficit / (273.15 + storm.air.temperature)).sqrt();
    let first = (0..=300)
        .step_by(5)
        .find(|age| !at(&format!("tower.at{age}")).parcels().is_empty())
        .expect("growing feeder");
    for age in [first, 300, 400] {
        let field = at(&format!("tower.at{age}"));
        let reach = 0.5 * speed * f64::from(age + 5 - first);
        assert!(field.parcels().iter().all(|p| {
            p.phase == Condensate::Cloud && p.radii[0] <= reach && p.radii[2] <= 1.05 * reach
        }));
    }
    assert_eq!(phases("tower.at1200"), [true; 3]);
    assert_eq!(phases("tower.control.at1200"), [true, false, false]);
    assert_eq!(phases("tower.at2400"), [false, false, true]);
    assert_eq!(phases("tower.at3000"), [false; 3]);
}

#[test]
fn the_same_shower_reaches_only_one_station() {
    let take = "squall.control".parse::<Passage>().unwrap();
    let [x, z] = take.forcing().station;
    let (source, mut state) = take.weather().unwrap();
    let (line, _) = "squall".parse::<Passage>().unwrap().weather().unwrap();
    let mut dry = source.frame(&state);
    let mut wet = line.frame(&state);
    let mut peak = 0.0_f64;
    let rain = |f: &FrontFrame, x, z| f.concentrations([x, 3.0, z]).unwrap()[2];
    for tick in 1..=90 {
        state.step(tick, 1.0 / 3.0).unwrap();
        line.sample_into(&state, &mut wet);
        source.sample_into(&state, &mut dry);
        assert_eq!(wet.parcels(), dry.parcels());
        assert_eq!(rain(&dry, 0., 0.), 0.);
        assert_eq!(rain(&wet, x, z), 0.);
        let at_coast = rain(&wet, 0., 0.);
        assert!((rain(&dry, -x, -z) - at_coast).abs() < 1e-10);
        peak = peak.max(at_coast);
    }
    assert!(peak > 0.5);
    assert_eq!(rain(&wet, 0., 0.), 0.);
}

#[test]
fn the_ice_supply_moves_with_the_mean_wind_while_crystals_fall_through_shear() {
    let stationary = at("veil.control.at2700");
    let sheared = at("veil.at2700");
    let supply = |f: &FrontFrame| {
        assert!(f.parcels().is_empty() && f.mixed_layer().is_none());
        let ice = f.cirrus().unwrap();
        let [x, _, z] = ice.origin();
        let [a, b] = ice.plume().unwrap().centre;
        [x + a, z + b]
    };
    assert_eq!(supply(&stationary), supply(&sheared));
    assert_eq!(supply(&sheared), [5200., -1100.]);
    let straight = stationary.cirrus().unwrap();
    let trail = sheared.cirrus().unwrap();
    assert_eq!(straight.releases(), trail.releases());
    assert_eq!(straight.lag(), [0., 0.]);
    assert_eq!(trail.lag(), [15975., 7100.]);
    let overhead = |f: &FrontFrame| f.concentrations([0., 9490., 0.]).unwrap()[1];
    assert!(overhead(&sheared) > 0.1);
    assert_eq!(overhead(&at("veil")), 0.);
    assert_eq!(overhead(&at("veil.at5400")), 0.);

    let rough = at("veil.rough.at2700");
    let other = rough.cirrus().unwrap();
    assert_eq!(other.releases(), trail.releases());
    assert_eq!(other.lag(), trail.lag());
    assert_eq!(other.origin(), trail.origin());
    assert_eq!(other.optical_depth(), trail.optical_depth());
    assert_eq!(overhead(&sheared), overhead(&rough));
    assert_eq!(trail.smooth_column_fraction(), 0.30);
    assert_eq!(other.smooth_column_fraction(), 0.);
    let (front, _) = "veil".parse::<Passage>().unwrap().weather().unwrap();
    for x in [-0.01, 1.01, f64::INFINITY, f64::NAN] {
        assert!(front.clone().with_smooth_ice_columns(x).is_err());
    }
}

#[test]
fn reversing_the_middle_wind_leaves_the_ice_and_local_overturning_alone() {
    let across = at("winds.at1000");
    let reverse = at("winds.control.at1000");
    assert_eq!(across.cirrus(), reverse.cirrus());
    assert!(across.cirrus().unwrap().plume().unwrap().mixing > 0.5);
    let mid = across.mixed_layer().unwrap();
    let other = reverse.mixed_layer().unwrap();
    assert_eq!(mid.limits(), [4240., 4400.]);
    assert_eq!(mid.parcels(), other.parcels());
    assert_eq!(mid.origin(), [1700., 0., 8000.]);
    assert_eq!(other.origin(), [-1700., 0., -8000.]);
    let p = mid
        .parcels()
        .iter()
        .max_by(|a, b| a.concentration.total_cmp(&b.concentration))
        .unwrap();
    let [x, y, z] = p.centre;
    let a = across.concentrations([x + 1700., y, z + 8000.]).unwrap();
    let b = reverse.concentrations([x - 1700., y, z - 8000.]).unwrap();
    assert!(a[0] > 0.05 && (a[0] - b[0]).abs() < 1e-10);
    assert_eq!(a[1..], [0.; 2]);
}

#[test]
fn closing_reaches_rain_after_ice_and_the_dry_subcloud_layer_only_changes_the_fall() {
    let (a, mut state) = "closing".parse::<Passage>().unwrap().weather().unwrap();
    let (b, _) = "closing.control"
        .parse::<Passage>()
        .unwrap()
        .weather()
        .unwrap();
    let mut wet = a.frame(&state);
    let mut dry = b.frame(&state);
    let mut peak = 0.0_f64;
    let mut virga = 0.0_f64;
    let aloft = |f: &FrontFrame, y| f.concentrations([0., y, 0.]).unwrap();
    assert_eq!(aloft(&wet, 3300.), [0.; 3]);
    assert!(aloft(&wet, 9300.)[1] > 0.);
    for tick in 1..=360 {
        state.step(tick, 1.).unwrap();
        a.sample_into(&state, &mut wet);
        b.sample_into(&state, &mut dry);
        assert_eq!(wet.cirrus(), dry.cirrus());
        assert_eq!(wet.deck().unwrap().columns(), dry.deck().unwrap().columns());
        assert_eq!(aloft(&dry, 2.)[2], 0.);
        peak = peak.max(aloft(&wet, 2.)[2]);
        let n = thrum_cloud_model::Deck::SIDE;
        let base = wet.deck().unwrap().columns()[(n / 2) * (1 + n)][0];
        virga = virga.max(aloft(&dry, f64::from(base) - 125.)[2]);
        if tick == 120 {
            assert!(aloft(&wet, 3450.)[0] > 0.1);
            assert_eq!(peak, 0.);
        }
    }
    assert!(peak > 0.3 && virga > 0.1);
    assert_eq!(wet, at("closing.at21600"));
    assert_eq!(dry, at("closing.control.at21600.walk"));
}

#[test]
fn the_bank_lifts_before_breaking_and_needs_surface_heating() {
    let liquid = |f: &FrontFrame, y| f.concentrations([0., y, 0.]).unwrap()[0];
    let wet = at("lifting");
    let lifted = at("lifting.at3600.solar");
    let gone = at("lifting.at7200");
    assert!(liquid(&wet, 1.6) > 0.3);
    assert_eq!(liquid(&lifted, 1.6), 0.0);
    assert!(liquid(&lifted, 36.0) > 0.3);
    assert_eq!(lifted, at("lifting.at3600.walk"));
    assert_eq!(liquid(&gone, 36.), 0.);
    assert!(liquid(&at("lifting.control.at7200.solar"), 1.6) > 0.3);
    assert_eq!(at("lifting.at899"), at("lifting.at899.control"));
}

#[test]
fn the_land_heating_opens_more_streets_inland_under_the_same_wind() {
    let n = thrum_cloud_model::Deck::SIDE;
    let count = |f: &FrontFrame, land: bool| {
        f.deck()
            .unwrap()
            .columns()
            .chunks_exact(n)
            .skip(n / 8)
            .take(n * 3 / 4)
            .map(|row| {
                let x = if land { n / 8 } else { n / 2 };
                row[x..x + n * 3 / 8].iter().filter(|c| c[2] > 0.18).count()
            })
            .sum::<usize>()
    };
    for seed in [33, 39] {
        let start = at(&format!("streets.seed{seed}"));
        let warm = at(&format!("streets.at5400.seed{seed}"));
        let control = at(&format!("streets.control.at5400.seed{seed}"));
        assert_eq!(
            warm.deck().unwrap().travel(),
            control.deck().unwrap().travel()
        );
        assert!(count(&start, true) > count(&warm, true) * 2);
        let inland = count(&control, true) - count(&warm, true);
        let offshore = count(&control, false).abs_diff(count(&warm, false));
        assert!(inland > offshore * 3 && inland > n * n / 24);
    }
}

#[test]
fn the_two_lighting_references_are_stationary_at_fixed_sun() {
    let field = at("overcast");
    let deck = field.deck().unwrap();
    let n = thrum_cloud_model::Deck::SIDE;
    let clear = at("clear");
    assert_eq!(deck.mixing(), 0.0);
    assert!(at("streets").deck().unwrap().mixing() > 0.0);
    assert!(
        clear.parcels().is_empty()
            && clear.deck().is_none()
            && clear.mixed_layer().is_none()
            && clear.cirrus().is_none()
    );
    // The field stays fixed while its publication time advances. A
    // receiver must still reject the earlier frame as stale.
    let (source, state) = "overcast.at4800"
        .parse::<Passage>()
        .unwrap()
        .weather()
        .unwrap();
    let later = source.frame(&state);
    assert_eq!(later.origin(), field.origin());
    assert_eq!(later.normal(), field.normal());
    assert_eq!(later.deck(), field.deck());
    assert_eq!(later.cirrus(), field.cirrus());
    assert_eq!(later.mixed_layer(), field.mixed_layer());
    assert_eq!(later.parcels(), field.parcels());
    assert_eq!(later.freezing_profile(), field.freezing_profile());
    assert_eq!(
        field.precipitation(field.origin(), &state, state.tick()),
        thrum_cloud_model::PrecipitationSample::Stale
    );
    let centre = deck.columns()[(n + 1) * (n / 2)];
    assert!(centre[2] > 0.4 && centre[3] == 0.);
    for row in deck.columns().chunks_exact(n).skip(8).take(n - 16) {
        for column in &row[8..n - 8] {
            assert_eq!(*column, centre);
        }
    }
}

#[test]
fn the_downwind_lens_holds_while_air_flows_through_and_the_cap_drives_off_first() {
    let take = |name: &str| name.parse::<Passage>().unwrap().forcing();
    let mut cross = take("ridge");
    let along = take("ridge.control");
    assert_eq!(cross.parameters.wind[0], along.parameters.wind[1]);
    cross.parameters.wind = along.parameters.wind;
    assert_eq!(cross, along);
    let n = thrum_cloud_model::Deck::SIDE;
    for seed in [33, 39] {
        let field = |time| at(&format!("ridge.at{time}.seed{seed}"));
        let start = field(0);
        let wet = field(900);
        let clearing = field(1530);
        let dry = field(2700);
        let across = at(&format!("ridge.control.at900.seed{seed}"));
        let liquid = |f: &FrontFrame, x, y| f.concentrations([x, y, -1680.0]).unwrap()[0];
        let counts = |f: &FrontFrame| {
            let cols = f.deck().unwrap().columns();
            assert_eq!(cols.len(), n * n * 2);
            let (low, high) = cols.split_at(n * n);
            [low, high].map(|cells| cells.iter().filter(|c| c[2] > 0.112).count())
        };
        for frame in [&start, &wet] {
            assert!(liquid(frame, 880., 2170.) > 0.38);
            assert!(liquid(frame, 6450., 4430.) > 0.27);
            assert_eq!(liquid(frame, -4600., 4430.), 0.);
            assert_eq!(liquid(frame, 6450., 3100.), 0.);
        }
        assert_eq!(wet.deck().unwrap().travel(), [12600., 0.]);
        assert_ne!(
            start.deck().unwrap().columns(),
            wet.deck().unwrap().columns()
        );
        assert_eq!(counts(&clearing)[0], 0);
        assert!(counts(&clearing)[1] > 20);
        for f in [dry, across] {
            assert_eq!(counts(&f), [0, 0]);
        }
    }
}

#[test]
fn the_elevated_moist_layer_condenses_across_a_clear_gap_without_moving_the_lower_clouds() {
    let dry = "ridge".parse::<Passage>().unwrap().forcing();
    let mut wet = "ridge.layers".parse::<Passage>().unwrap().forcing();
    assert!(wet.upper_ridge.take().is_some());
    assert_eq!(dry, wet);
    let at_level = |field: &FrontFrame, y| field.concentrations([6450., y, -1680.]).unwrap()[0];
    let area = thrum_cloud_model::Deck::SIDE.pow(2);
    for seed in [33, 39] {
        for t in [0, 900, 1530, 2700] {
            let one = at(&format!("ridge.at{t}.seed{seed}"));
            let two = at(&format!("ridge.layers.at{t}.seed{seed}"));
            let deck = two.deck().unwrap();
            assert_eq!(deck.columns().len(), 3 * area);
            assert_eq!(one.deck().unwrap().columns(), &deck.columns()[..2 * area]);
            assert_eq!(at_level(&one, 5250.), 0.);
            assert_eq!(at_level(&two, 4860.), 0.);
            if t == 2700 {
                assert!(deck.columns().iter().all(|c| c[2] == 0.));
            } else {
                assert!(at_level(&two, 4430.) > 0.27);
                assert!(at_level(&two, 5250.) > 0.27);
            }
        }
        let along = at(&format!("ridge.control.layers.at900.seed{seed}"));
        assert!(along.deck().unwrap().columns().iter().all(|c| c[2] == 0.));
    }
}

#[test]
fn the_coast_runs_into_night_around_a_single_fixed_pole() {
    use glam::{Mat3, Vec3};
    for name in ["clear", "overcast", "streets"] {
        let take = format!("{name}.solar").parse::<Passage>().unwrap();
        assert_eq!(take.duration(), 9000);
        assert_eq!(take.solar_epoch(), Some(17.43));
        assert_eq!(name.parse::<Passage>().unwrap().solar_epoch(), None);
        let survey = take.survey().unwrap();
        let rotation = |tick| {
            let sun = survey.sky(tick, 0.).toward_sun();
            let columns = super::night::basis(Passage::NOON, sun);
            assert_eq!(columns[0], sun);
            let matrix = Mat3::from_cols_array_2d(&columns);
            assert!((matrix.transpose() * matrix).abs_diff_eq(Mat3::IDENTITY, 1e-5));
            assert!(matrix.determinant() > 0.);
            matrix
        };
        let start = rotation(0);
        let end = rotation(9000);
        assert!(start.x_axis.y > 0.);
        assert!(end.x_axis.y < (-18.0_f32).to_radians().sin());
        assert_eq!(start.z_axis, end.z_axis);
        let travelled = Vec3::angle_between(start.x_axis, end.x_axis);
        assert!((travelled - 37.5_f32.to_radians()).abs() < 1e-5);
        let later = format!("{name}.solar.at9000")
            .parse::<Passage>()
            .unwrap()
            .survey()
            .unwrap();
        assert_eq!(survey.sky(9000, 0.), later.sky(0, 0.));
    }
}

#[test]
fn the_survey_turns_the_camera_and_follows_the_sun_without_moving_the_air() {
    for name in ["squall", "lifting", "ridge"] {
        let here = |tag: &str| format!("{name}{tag}").parse::<Passage>().unwrap();
        let take = here(".at1200");
        let survey = take.survey().unwrap();
        let walk = here(".walk.at1200").survey().unwrap();
        let solar = here(".solar.at1200").survey().unwrap();
        assert_eq!(walk.landmarks, survey.landmarks);
        let start = survey.sky(0, 0.);
        assert_eq!(start, survey.sky(1200, 0.));
        assert_eq!(start, walk.sky(0, 0.));
        assert_ne!(start.camera, walk.sky(500, 0.).camera);
        assert_ne!(
            solar.sky(0, 0.).toward_sun(),
            solar.sky(1200, 0.).toward_sun()
        );
        let [near, _, far] = survey.landmarks.map(glam::Vec3::from);
        let origin = glam::Vec3::from(start.camera.position);
        assert!(near.distance(origin) < far.distance(origin));
        assert_eq!(
            at(&format!("{name}.at1200")),
            at(&format!("{name}.solar.at1200.walk"))
        );
    }
}

#[test]
fn steady_forcing_survives_pause_resume_and_seeking_in_every_passage() {
    for (name, tick) in [
        ("tower", 1200),
        ("squall", 1280),
        ("veil", 2400),
        ("winds", 950),
        ("closing", 20700),
        ("lifting", 3580),
        ("streets", 3745),
        ("ridge", 840),
        ("ridge.layers", 840),
    ] {
        let (source, mut state) = name.parse::<Passage>().unwrap().weather().unwrap();
        let mut replay = state.clone();
        let advance = |state: &mut thrum_cloud_model::State, end: u64| {
            for i in state.tick() + 1..=end {
                state.step(i, 0.016_666_667).unwrap();
            }
        };
        advance(&mut state, tick);
        advance(&mut replay, tick / 2);
        let held = source.frame(&replay);
        assert_eq!(held, source.frame(&replay));
        advance(&mut replay, tick);
        let live = source.frame(&state);
        assert_eq!(live, source.frame(&replay));
        let sought = at(&format!("{name}.at{tick}"));
        // An integer weather second differs from an integral number of
        // rounded 16,666,667 ns steps by at most 0.000432 s over six hours.
        for point in [
            [0., 1.62, 0.],
            [0., 36., 0.],
            [600., 830., -380.],
            [6450., 4430., -1680.],
            [0., 9560., 0.],
        ] {
            for (a, b) in live
                .concentrations(point)
                .unwrap()
                .into_iter()
                .zip(sought.concentrations(point).unwrap())
            {
                assert!((a - b).abs() < 0.0002, "{name} {point:?}: {a} versus {b}");
            }
        }
    }
}

#[test]
fn coarse_extinction_distinguishes_air_ice_and_rain_without_mutating_the_field() {
    use thrum_clouds::front_extinction;
    let empty = at("clear");
    assert!(front_extinction(&empty, [f64::NAN, 0., 0.]).is_err());
    let eye = [0., 1.5, 0.];
    assert_eq!(front_extinction(&empty, eye).unwrap(), 0.);
    let wet = at("closing.at21600");
    let dry = at("closing.control.at21600");
    assert!(front_extinction(&wet, eye).unwrap() > 0.);
    assert_eq!(front_extinction(&dry, eye).unwrap(), 0.);
    let veil = at("veil.at2700");
    let top = veil.cirrus().unwrap();
    let point = [0., top.origin()[1] - 0.5 * top.depth(), 0.];
    let (other, crystals) = veil.constituents(point).unwrap();
    assert_eq!(other, [0.; 3]);
    assert!(crystals > 0.);
    assert_eq!(veil.concentrations(point).unwrap()[1], crystals);
    let tau = front_extinction(&veil, point).unwrap() * top.depth();
    // The bulk concentration peaks at one, but the specified optical
    // depth is for the integral, with envelope mean ∫ 4 f (1−f) df = 2/3.
    assert!((tau * (2. / 3.) - crystals * top.optical_depth()).abs() < 1.0e-9);
}

#[test]
fn the_tower_changes_phase_without_losing_its_occupied_volume() {
    let field = at("tower.at1200");
    let [x, y, z] = field.origin();
    let [nx, nz] = field.normal();
    let mut mixed = false;
    for p in field
        .parcels()
        .iter()
        .filter(|p| p.phase == Condensate::Cloud)
    {
        let [a, b, c] = p.centre;
        let point = [x + nz * a + nx * c, y + b, z - nx * a + nz * c];
        let ([q, anvil, rain], _) = field.constituents(point).unwrap();
        if rain > 0. || anvil > 0. || q <= 0.112 {
            continue;
        }
        let f = field.frozen_fraction(point[1]).unwrap();
        mixed |= f > 0.1 && f < 0.9;
        let u = ((q - 0.112) / (0.58 - 0.112)).clamp(0., 1.);
        let expected = u * u * (3. - 2. * u) * (0.030 * (1. - f) + 0.00405 * f);
        assert!((thrum_clouds::front_extinction(&field, point).unwrap() - expected).abs() < 1e-10);
    }
    assert!(mixed);
}

#[test]
fn the_unbroken_deck_intercepts_even_a_tangent_ray() {
    // At sea level an exactly horizontal ray first sees this deck
    // about 89 km away. Use the independent spherical height here.
    let atmosphere = at("overcast");
    let r = f64::from(thrum_render::atmosphere::PLANET_RADIUS_METRES);
    for [x, z] in [[1., 0.], [-0.6, 0.8], [0., -1.]] {
        let path = |slope: f64| {
            let at = |i| {
                let d = (f64::from(i) + 0.5) * 500.;
                let y = (r + 2. + d * slope).hypot(d) - r;
                thrum_clouds::front_extinction(&atmosphere, [d * x, y, d * z]).unwrap()
            };
            (0..400).map(at).sum::<f64>() * 500.
        };
        for slope in [0., 0.005, 0.01, 0.03, 0.1] {
            assert!(path(slope) > 12.);
        }
    }
}

#[test]
fn only_high_and_ultra_passages_request_screen_contact_on_solid_receivers() {
    use thrum_app::sky::{Camera, Controls, Look, SkyGame};
    use thrum_render::capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest};
    use thrum_water::quality::Preset;
    for preset in Preset::ALL {
        let camera = Camera::look_at([0., 2., 0.], [1., 2., 0.], 60.);
        let game = SkyGame::new(Controls::new(), camera, |_, _| {}).with_look(Look::reference());
        let scene = super::light_scene(game, preset.into()).unwrap();
        let request = scene.ambient_occlusion();
        if matches!(preset, Preset::Low | Preset::Medium) {
            assert_eq!(request, AmbientOcclusionRequest::Off);
        } else {
            assert!(
                matches!(request,AmbientOcclusionRequest::Radius{metres,preferred:AmbientOcclusionMethod::ScreenSpace} if (0.5..=0.8).contains(&metres))
            );
        }
    }
}
