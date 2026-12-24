use super::{Site, bed};
use thrum_water_model::{Sheet, SurfProfile, SurfSheet, highest_triangle};

#[test]
fn sky_turn_follows_walk_progress_with_manual_aim() {
    let mut walk = super::Walk::new();
    walk.aim.pan = 4.;
    walk.aim.tilt = -2.;
    assert_eq!(
        walk.look(Site::Lake).map(f32::to_bits),
        [4.0, -2.0].map(f32::to_bits)
    );
    walk.aim.follow_sky = true;
    let mut previous = walk.look(Site::Lake);
    for step in 0..=1080 {
        walk.seconds = f64::from(step) / 60.;
        let eye = walk.look(Site::Lake);
        for axis in 0..2 {
            assert!((eye[axis] - previous[axis]).abs() < 0.18);
        }
        previous = eye;
        let paused = super::Walk {
            seconds: 0.,
            play: false,
            progress: walk.seconds / 18.,
            ..walk
        };
        assert_eq!(
            eye.map(f32::to_bits),
            paused.look(Site::Lake).map(f32::to_bits)
        );
        let mut ordinary = walk;
        ordinary.aim.follow_sky = false;
        assert_eq!(
            walk.point(Site::Lake).map(f64::to_bits),
            ordinary.point(Site::Lake).map(f64::to_bits)
        );
    }
    assert_eq!(previous.map(f32::to_bits), [-37., 9.].map(f32::to_bits));
    walk.seconds = 80.;
    assert_eq!(
        walk.look(Site::Sea).map(f32::to_bits),
        previous.map(f32::to_bits)
    );
}

// A test of its own for each site: a shore takes seconds to survey. The full river walk is built in the discharge
// and storage test, so its first run cooks the reach just once.
#[test]
fn the_lake_walk_builds_with_the_shipping_water_profile() {
    super::shore(Site::Lake, true, None, None).expect("lake shore");
}

#[test]
fn the_reef_walk_builds_with_the_shipping_water_profile() {
    super::shore(Site::Reef(super::Reef::default()), true, None, None).expect("reef shore");
}

#[test]
fn the_sea_walk_builds_with_the_shipping_water_profile() {
    let scene = super::shore(Site::Sea, true, None, None).expect("sea shore");
    let chart = scene.map.lock().unwrap();
    let run = chart.surf_profile().unwrap().section.breaker().unwrap();
    let [_, s, _, _, drop, span] = run.strike().expect("a plunging beach wave");
    let (origin, axis) = run.transect();
    let x = origin[0] + axis[0] * s;
    let (incident, _) = run.incident();
    swash(&chart, std::f64::consts::TAU / incident.frequency());
    let swell = bed::forcing(Site::Sea).swells.remove(0);
    let height = 8.0_f64.sqrt() * incident.amplitude;
    assert!((height - swell.significant_height).abs() < 1e-10);
    assert!(x > 3.0 && x < origin[0] && drop > 0.0 && span > 0.0);
    let clouds = crate::clouds::Selection::from_query("clouds=fair").unwrap();
    let _game = clouds.over_walk(scene.game).expect("open-sky clouds");
}

// Follow one period through the shipping query. The centre transect
// straddles the rolling front, still shoreline, returning sheet and dune.
fn swash(chart: &thrum_water_model::Map, period: f64) {
    let spectrum = super::incoming(&bed::forcing(Site::Sea)).unwrap();
    let profile = crate::island::surf_water_profile(&spectrum);
    let field = crate::floating::fallback(&spectrum, profile.waves.choppiness).unwrap();
    let mut regular = spectrum;
    regular.long.truncate(1);
    let single = crate::floating::fallback(&regular, profile.waves.choppiness).unwrap();
    check_arrivals(chart, &single, period);
    check_wind_waves(chart, &field, period);
    let gauge = |x: f64, fraction: f64| {
        let p = [x, 0.];
        let row = chart.sample(p).unwrap();
        let bed = row.bed.unwrap();
        let s = chart.surf_sheet(&field, 0, period * fraction).unwrap();
        let q = s.surface_on_row(p, row).unwrap();
        let thickness = q.sample.height - bed;
        assert_eq!(thickness > 0., q.wet);
        (thickness, q.sample.velocity[0])
    };
    // Measure from the trough at the offshore gauge. The first rise
    // must reach successive gauges in order, even across a phase wrap.
    let mut previous = 0;
    let mut moved = false;
    for (x, level) in [
        (4., 0.55),
        (0., 0.26),
        (-2., 0.15),
        (-4., 0.09),
        (-5., 0.045),
    ] {
        let p = [x, 0.];
        let row = chart.sample(p).unwrap();
        let bed = row.bed.unwrap();
        // The previous pulse may still be draining here at the start.
        let mut below = false;
        let tick = (0..128)
            .find(|j| {
                let time = period * (0.74 + f64::from(*j) / 128.);
                let s = chart.surf_sheet(&field, 0, time).unwrap();
                // The front folds over the returning flow. A material point
                // moves along X, but the gauge stays at the same world column.
                moved |= (s.forward(p).world[0] - x).abs() > 0.001;
                let top = s.surface_on_row(p, row).unwrap().sample.height;
                below |= top < bed + 0.75 * level;
                below && top > bed + level
            })
            .expect("arrival");
        assert!(
            tick > previous,
            "arrival at {x} m, tick {tick} after {previous}"
        );
        previous = tick;
    }
    assert!(moved, "the surveyed gauges must exercise the rolling front");
    let dry = gauge(-4., 0.25);
    let inward = gauge(-4., 0.4375);
    let slack = gauge(-4., 0.625);
    let drain = gauge(-4., 0.9375);
    assert!(
        dry.0 < 0. && inward.0 > 0.08 && inward.1 < -0.75,
        "{dry:?} {inward:?}"
    );
    assert!(slack.0 > inward.0 && slack.1.abs() < 0.4, "{slack:?}");
    assert!(drain.0 > 0. && drain.0 < 0.08 && drain.1 > 0.4, "{drain:?}");
    let returning = gauge(-4., 1.);
    let start = gauge(-4., 0.);
    assert!((returning.0 - start.0).abs() < 0.001 && (returning.1 - start.1).abs() < 0.02);
}

// Keep the same swell and survey. A crossing wind sea moves successive
// flanks relative to the centre even at the same incident phase.
fn check_wind_waves(chart: &thrum_water_model::Map, field: &thrum_water_model::Field, period: f64) {
    let run = chart.surf_profile().unwrap().section.breaker().unwrap();
    let x = run.transect().0[0] - run.strike().unwrap()[1];
    let across = 7. * run.runup().unwrap().grid()[3];
    let mut movement = [0_f64; 3];
    for i in 0..64 {
        let t = period * f64::from(i) / 64.;
        let left = chart.surf_sheet(field, 0, t).unwrap();
        let right = chart.surf_sheet(field, 0, t + period).unwrap();
        for (sum, z) in movement.iter_mut().zip([-across, 0., across]) {
            let at = [x, z];
            *sum += (left.forward(at).world[0] - right.forward(at).world[0]).abs() / 64.;
        }
    }
    assert!(movement[0] > 0.01 && movement[2] > 0.01, "{movement:?}");
    assert!(movement[1] < 0.001, "{movement:?}");
}

// Align material motion at the break using only the direction of the
// incident train, then include its extra travel over the surveyed bar.
fn check_arrivals(chart: &thrum_water_model::Map, field: &thrum_water_model::Field, period: f64) {
    let run = chart
        .surf_profile()
        .expect("surf")
        .section
        .breaker()
        .expect("breaker");
    let strip = run.runup().expect("beach strip");
    let lags = strip.arrival_delays();
    let x = run.transect().0[0] - run.strike().expect("impact")[1];
    let (wave, _) = run.incident();
    let position = |z, t| {
        chart
            .surf_sheet(field, 0, t)
            .expect("sheet")
            .forward([x, z])
            .world[0]
    };
    let mid = lags.len() / 2;
    let offset = 7. * strip.grid()[3];
    for (index, z) in [(mid - 7, offset), (mid + 7, -offset)] {
        let delay = lags[index] * period;
        assert!(delay * z > 0. && delay.abs() > 0.2, "{z}: {delay}");
        let planar = wave.wave_vector[1] * z / wave.frequency();
        let mut straight = 0.;
        let mut aligned = 0.;
        for i in 0..64 {
            let t = period * f64::from(i) / 64.;
            let reference = position(0., t);
            straight += (reference - position(z, t + planar)).abs();
            aligned += (reference - position(z, t + planar + delay)).abs();
        }
        assert!(aligned < 0.25 * straight, "{z}: {aligned} of {straight}");
    }
}

// Exhaust a strip of the constant cross-shore transect in material order.
// Supplied field samples have no captured or authored frame dependency.
fn crossings(sheet: &SurfSheet<'_>, point: [f64; 2]) -> Vec<f64> {
    let mut hits = Vec::new();
    let slice = |i: i32| {
        (0..=8)
            .map(|j| {
                sheet.forward([
                    point[0] + f64::from(i) * 0.25,
                    point[1] + f64::from(j - 4) * 0.25,
                ])
            })
            .collect::<Vec<_>>()
    };
    let mut last = slice(-40);
    for i in -39..=40 {
        let line = slice(i);
        for (pair, next) in last.windows(2).zip(line.windows(2)) {
            for triangle in [[pair[0], pair[1], next[1]], [pair[0], next[1], next[0]]] {
                if let Some(y) = highest_triangle(point, [triangle]) {
                    hits.push(y);
                }
            }
        }
        last = line;
    }
    hits.sort_by(f64::total_cmp);
    hits.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    hits
}

#[test]
fn shoaling_opens_an_air_column_and_support_stays_on_the_roof() {
    let site = Site::Reef(super::Reef::default());
    let (mut map, _) = bed::prepare(site, None).unwrap();
    let spectrum = super::incoming(&bed::forcing(site)).unwrap();
    let section = super::reef_section(map.bed(), &spectrum).unwrap();
    let run = section.breaker().unwrap();
    let (wave, _) = run.incident();
    let (offshore, axis) = run.transect();
    let entry = offshore[0] + axis[0] * run.grid().0;
    let [hit, x, _, _, _, span] = run.strike().unwrap();
    let z = 0.038;
    let time = hit
        + (wave.phase + wave.wave_vector[0] * entry + wave.wave_vector[1] * z) / wave.frequency();
    let column = [offshore[0] + axis[0] * (x - 0.8 * span), z];
    map.enable_surf(SurfProfile {
        section,
        ..Default::default()
    })
    .unwrap();
    let profile = crate::island::surf_water_profile(&spectrum);
    let field = crate::floating::fallback(&spectrum, profile.waves.choppiness).unwrap();
    let sheet = map.surf_sheet(&field, 0, time - 0.11).expect("surf");
    let hits = crossings(&sheet, column);
    assert_eq!(hits.len(), 3, "{time} {column:?} {hits:?}");
    assert!(
        hits[1] - hits[0] > 0.75 && hits[2] > hits[1] + 0.1,
        "{hits:?}"
    );
    let answer = sheet
        .surface_on_row(column, map.sample(column).expect("sea"))
        .expect("column");
    assert!(
        (answer.sample.height - hits[2]).abs() < 0.11,
        "{answer:?} {hits:?}"
    );
    // The following crest reaches an alongshore station later by the
    // incident phase delay, regardless of which observation path is used.
    let advance = 19.0;
    let down = [column[0], column[1] + advance];
    let earlier = crossings(&sheet, down);
    assert_eq!(earlier.len(), 1, "{earlier:?}");
    let later = map
        .surf_sheet(
            &field,
            0,
            time - 0.11 + wave.wave_vector[1] * advance / wave.frequency(),
        )
        .unwrap();
    let over = crossings(&later, down);
    assert_eq!(over.len(), 3, "{over:?}");
    for (a, b) in hits.iter().zip(over) {
        assert!((a - b).abs() < 0.12, "{a} {b}");
    }
    let spent = map.surf_sheet(&field, 0, time + 0.38).unwrap();
    assert_eq!(crossings(&spent, column).len(), 1);
}
