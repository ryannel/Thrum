//! Put your own surveyed river on the water map, and see why it does or doesn't ripple.
//!
//! `cargo run --release -p water-scene --example surveyed_river` registers the survey.
//! Add `-- --unregistered` to omit `Map::add_river` and read the engine's correction.
//! Replace `survey` with your own bed, levels and currents. Nothing here solves a river.
#[cfg(target_os = "macos")]
use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};
#[cfg(target_os = "macos")]
use thrum_water_model::{
    Bed, Body, BodyKind, Chart, ChartSamples, FlowBands, FlowBandsProfile, FlowSample, Gauge, Map,
    River, Stage,
};

/// A survey on one lattice. Every list holds one entry per bed sample, x fastest.
#[cfg(target_os = "macos")]
struct Survey {
    /// World x/z of the first sample, metres.
    origin: [f64; 2],
    /// Metres between samples.
    spacing: f64,
    /// Samples along x and z.
    size: [usize; 2],
    /// Bed elevation, metres.
    bed: Vec<f64>,
    /// Water level, metres. A dry sample's level lies below its bed.
    levels: Vec<f64>,
    /// World x/z velocity, metres a second. Zero where dry.
    currents: Vec<[f64; 2]>,
    /// Ripple height over what depth and speed alone give, such as 2 among boulders.
    boulders: Vec<f64>,
    /// Manning's roughness of the bed.
    manning: f64,
}

/// A stream one metre to a sample: a fast gravel riffle, then a slow pool, bending as it falls.
#[cfg(target_os = "macos")]
fn survey() -> Survey {
    let size = [25, 41];
    let mut s = Survey {
        origin: [-12., -20.],
        spacing: 1.,
        size,
        bed: Vec::new(),
        levels: Vec::new(),
        currents: Vec::new(),
        boulders: Vec::new(),
        manning: 0.045,
    };
    for z in -20_i32..=20 {
        let z = f64::from(z);
        let centre = 2. * (0.12 * z).sin();
        let turn = 0.24 * (0.12 * z).cos();
        // Depth eases from the riffle upstream to the pool downstream.
        let depth = 0.15 + 0.85 * ((z + 4.) / 8.).clamp(0., 1.);
        let level = 0.4 - 0.01 * z;
        for x in -12_i32..=12 {
            let wet = (f64::from(x) - centre).abs() <= 4. && z.abs() <= 17.;
            s.bed.push(if wet { level - depth } else { level + 1.5 });
            s.levels.push(level);
            s.boulders.push(if z < -4. { 2. } else { 1. });
            // One discharge along the reach: the shallows run faster than the pool.
            let along = 0.33 / depth;
            s.currents
                .push(if wet { [along * turn, along] } else { [0.; 2] });
        }
    }
    s
}

#[cfg(target_os = "macos")]
const WIND: thrum_sea_model::Forcing = thrum_sea_model::Forcing {
    wind_speed: 3.,
    wind_direction: 3.34,
    fetch: 24.,
    swells: Vec::new(),
};

/// Prepare the map. The chart alone carries levels and currents. Registering the same arrays
/// as a river is what drives the two flow bands.
#[cfg(target_os = "macos")]
fn map(survey: &Survey, registered: bool) -> Result<Map, thrum_water_model::WaterError> {
    let fixed = Stage {
        min: 0.,
        max: 0.,
        value: 0.,
    };
    let bed = Bed::new(
        survey.origin,
        survey.spacing,
        survey.size,
        survey.bed.clone(),
    )?;
    let bands = FlowBands::new(FlowBandsProfile::default())?;
    let chop = thrum_river_model::Profile {
        band_rms: bands.variances().map(f64::sqrt),
        ..Default::default()
    };
    let depth = |i: usize| (survey.levels[i] - survey.bed[i]).max(0.);
    let count = survey.bed.len();
    let sample = FlowSample {
        levels: survey.levels.clone(),
        currents: survey.currents.clone(),
        // Ripple heights from each cell's depth and speed. Authored gains fit here too.
        gains: (0..count)
            .map(|i| {
                let [x, z] = survey.currents[i];
                chop.chop_gains(depth(i), x.hypot(z), survey.manning)
                    .map(|gain| gain * survey.boulders[i])
            })
            .collect(),
        // Watts a square metre lost to breaking, which feeds foam. None in this survey.
        loss: vec![0.; count],
    };
    // Cover the wet samples and the dry ring around them, so the banks hold the shoreline.
    let width = survey.size[0];
    let wet: Vec<_> = (0..count).filter(|&i| depth(i) > 0.).collect();
    let beside = |i: usize, j: usize| {
        (i % width).abs_diff(j % width) <= 1 && (i / width).abs_diff(j / width) <= 1
    };
    let footprint = (0..count)
        .map(|i| wet.iter().any(|&j| beside(i, j)))
        .collect();
    let body = Body {
        name: "Surveyed reach".into(),
        kind: BodyKind::Chart(Chart {
            footprint,
            levels: survey.levels.clone(),
            currents: survey.currents.clone(),
            ends: Vec::new(),
        }),
        level: 0.,
        stage: fixed,
        fetch: WIND.fetch,
        gains: [1.; 4],
    };
    let limits = thrum_water_model::Profile {
        margin_height: 0.5,
        swash_ratio: 0.6,
    };
    let mut map = Map::prepare(bed, vec![body], limits)?;
    map.set_flow_bands(Some(bands));
    if registered {
        map.add_river(River {
            name: "Surveyed reach".into(),
            gauge: Gauge::Stage(fixed),
            gauges: vec![0.],
            charts: vec![ChartSamples {
                body: 0,
                samples: vec![sample],
                wetting: Vec::new(),
            }],
        })?;
    }
    map.set_forcing(&WIND)?;
    Ok(map)
}

/// The wind waves' height variance in each layer, for the depth limit the probes read.
#[cfg(target_os = "macos")]
fn variances(spectrum: &thrum_sea_model::Spectrum) -> Result<[f64; 4], thrum_sea_model::SeaError> {
    use thrum_sea_model::LongWaves;
    let calm = LongWaves::new(Vec::new(), 0.)?;
    let long = LongWaves::new(spectrum.long.clone(), 0.)?;
    let layers = [long, calm.clone(), calm.clone(), calm];
    Ok(thrum_water_model::Field { layers }.variances())
}

#[cfg(target_os = "macos")]
#[expect(clippy::print_stdout, reason = "the example reports its probes")]
fn main() -> Result<(), Box<dyn Error>> {
    use thrum_app::offscreen::Offscreen;
    use thrum_app::sky::{Camera, ContentStatus, Controls, Look, SkyGame, headless_device_for};
    const FRAMES: u32 = 120;

    let registered = !std::env::args().any(|a| a == "--unregistered");
    let survey = survey();
    let map = map(&survey, registered).map_err(|e| format!("{}: {}", e.name, e.reason))?;
    let map = Arc::new(Mutex::new(map));
    let spectrum = thrum_water_model::wind_chop(&WIND)?;
    let wind = variances(&spectrum)?;
    let water =
        thrum_water::Water::mapped(Arc::clone(&map), spectrum, thrum_water::Profile::default())?;
    let report = water.report();
    let camera = Camera::look_at([0., 6., -24.], [0., 0., 4.], 60.);
    let game = SkyGame::new(Controls::new(), camera, |_, _| {})
        .with_look(Look::reference())
        .with_ground(None)
        .with_tick_duration(Duration::from_secs(1) / 60)?
        .with_contribution(Box::new(water), || ContentStatus::Drawn(1));

    // The same frame loop a window runs, on a fixed clock with no window.
    let (device, queue, capabilities) = pollster::block_on(headless_device_for(&game))?;
    let mut scene = Offscreen::new(game, &device, &capabilities, &queue, [640, 360])?;
    println!(
        "river registered: {registered}, {:?} samples {} m apart, bed roughness {}",
        survey.size, survey.spacing, survey.manning
    );
    let mut evaluations = 0;
    for frame in 0..FRAMES {
        let drawn = scene.step_at(Duration::from_secs(1) * frame / 60)?;
        device.poll(wgpu::PollType::wait_indefinitely())?;
        while scene.completed()?.is_some() {}
        if !drawn.submitted {
            return Err(format!("frame {frame} was not submitted").into());
        }
        let map = map.lock().map_err(|_| "water map")?;
        let report = report.lock().map_err(|_| "water report")?;
        evaluations += u32::from(report.flow_bands_ran == Some(true));
        if ![0, 1, FRAMES - 1].contains(&frame) {
            continue;
        }
        for (name, point) in [("riffle", [-1.5, -10.]), ("pool", [1.5, 8.])] {
            let probe = report
                .surveyed_flow(&map, 0, point, wind)
                .ok_or("body 0 is not a surveyed chart")?;
            let wet = probe.wet.ok_or("probe is dry")?;
            println!(
                "frame {frame:3} {name:6} at {point:?}: level {:.3} m, depth {:.2} m, velocity {:.2?} m/s, \
                 gains {:.3?} limited to {:.3?}, water time {:.3?} s, step {:.4?} s, evaluated {:?}, {:?}",
                wet.row.level,
                wet.depth,
                wet.row.current,
                probe.input_gains,
                probe.gains,
                probe.seconds,
                probe.elapsed,
                probe.evaluated,
                probe.support,
            );
            if frame == FRAMES - 1
                && let Some(correction) = probe.support.correction()
            {
                println!("{name}: {correction}");
            }
        }
    }
    println!("flow bands evaluated on {evaluations} of {FRAMES} frames");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
