//! Capture and cost driver for the shipped water weather selection.
use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use thrum_app::{
    offscreen::{
        Offscreen,
        writer::{ImageWriter, SpoolEncoding},
    },
    sky::{ContentStatus, SkyGame},
};
use thrum_render::runtime::FrameSample;
use water_scene::clouds::{
    Scene, Selection,
    passage::{Passage, VARIABLE},
};

#[derive(Clone, Copy, Debug)]
enum Take {
    Water(Selection),
    Passage(Passage),
    Walk(water_scene::shore::Site),
}

impl Take {
    fn select() -> Self {
        if let Ok(name) = std::env::var(VARIABLE) {
            if let Some(route) = name.strip_prefix("walk.") {
                let site = route.split('.').next().expect("walk site");
                assert!(matches!(site, "sea" | "lake" | "river" | "reef"));
                let water_scene::settings::Settings::Walk { site: walk, .. } =
                    water_scene::settings::Settings::from_query(&format!("?walk={site}"))
                else {
                    panic!("unknown walk")
                };
                return Self::Walk(walk);
            }
            Self::Passage(name.parse().expect("valid weather passage"))
        } else {
            Self::Water(
                Selection::from_variables(|name| std::env::var(name).ok())
                    .expect("select the weather first"),
            )
        }
    }

    fn build(self, enabled: bool) -> Scene {
        match self {
            Self::Water(selection) => selection.build(true, enabled),
            Self::Passage(take) => take.build(enabled),
            Self::Walk(..) => unreachable!("walks use fixed capture only"),
        }
        .expect("selected weather scene")
    }
}

pub(super) fn run(gpu: &thrum_test_support::Gpu, mode: &OsStr) {
    let mode = mode.to_str().expect("capture mode");
    let directory = PathBuf::from(std::env::var_os("THRUM_WATER_OUTPUT").expect("output folder"));
    std::fs::create_dir_all(&directory).expect("capture directory");
    let selection = Take::select();
    let original = water_scene::quality::launch();
    let front = match selection {
        Take::Water(s) => matches!(s.weather, water_scene::clouds::Weather::Front { .. }),
        Take::Passage(_) | Take::Walk(..) => true,
    };
    if front {
        let quality = water_scene::settings::quality_from_variables(|key| std::env::var(key).ok())
            .expect("THRUM_WATER_QUALITY must name a preset or setting=level pairs");
        water_scene::quality::set_launch(quality);
    }
    let commit = std::env::var("THRUM_WATER_COMMIT").expect("captured revision");
    let extent = match mode {
        "cost" | "fixed" => [2560, 1440],
        "cadence" | "passes" => {
            let height = std::env::var("THRUM_WEATHER_HEIGHT")
                .map_or(1440_u32, |s| s.parse().expect("output height"));
            assert!(matches!(height, 720 | 1080 | 1440));
            [height * 16 / 9, height]
        }
        "realtime" => [1280, 720],
        "scout" => [960, 540],
        _ => panic!("unknown weather capture mode {mode}"),
    };
    let enabled = std::env::var_os("THRUM_WATER_CLOUD_CONTROL").is_none();
    let mut record = if let Take::Walk(site) = selection {
        assert!(matches!(mode, "fixed" | "scout") && enabled);
        let (game, _) = water_scene::shore::build(site, true, None, None).expect("shore walk");
        let (mut runtime, device) = primed(gpu, game, extent);
        let edits = std::env::var("THRUM_WEATHER_WALK_EDITS").expect("shore controls");
        runtime.parameters(&edits).expect("shore controls");
        runtime.enable_capture(1).expect("submitted tap");
        let mut record = passage(&mut runtime, &device, &directory, None);
        record["walk_edits"] = serde_json::from_str(&edits).expect("applied edits");
        record
    } else if mode == "cost" {
        json!({"arms":([false, true].map(|enabled| cost(gpu, selection, extent, enabled)))})
    } else if matches!(mode, "cadence" | "passes") {
        cadence(gpu, selection, extent, enabled, mode == "passes")
    } else {
        capture(
            gpu,
            selection,
            extent,
            mode == "realtime",
            enabled,
            &directory,
        )
    };
    if !matches!(selection, Take::Water(_)) {
        record["passage"] = json!(std::env::var(VARIABLE).expect("weather passage"));
    }
    record["launch_quality"] = json!(water_scene::quality::launch().to_string());
    water_scene::quality::set_launch(original);
    record["target"] = json!("mac-metal");
    record["extent"] = json!(extent);
    record["commit"] = json!(commit);
    record["mode"] = json!(if mode == "scout" { "fixed" } else { mode });
    record["selection"] = match selection {
        Take::Water(s) => json!(format!("{s:?}")),
        Take::Passage(take) => json!(format!("{take:?}")),
        Take::Walk(site) => json!(format!("{site:?}")),
    };
    let record = serde_json::to_vec_pretty(&record).expect("capture report");
    let file = if mode == "scout" { "fixed" } else { mode };
    std::fs::write(directory.join(format!("{file}.json")), record).expect("save report");
}

fn cost(gpu: &thrum_test_support::Gpu, selection: Take, extent: [u32; 2], enabled: bool) -> Value {
    let scene = selection.build(enabled);
    let weather = scene.weather;
    let mut fixture = super::support::Fixture::from_game(gpu, extent, scene.game, scene.report);
    fixture.warm_cooked();
    for i in 0..8 {
        fixture.frame(1.0 + f64::from(i) / 60.0);
    }
    let mut missing = Vec::new();
    let frames: Vec<_> = (8..32)
        .filter_map(|i| {
            let sample = fixture.frame(1.0 + f64::from(i) / 60.0);
            if sample.gpu_pass_ns.is_none() {
                missing.push(format!("{:?}", sample.timing_fault));
                return None;
            }
            Some(timings(&sample))
        })
        .collect();
    assert!(
        frames.len() >= 16,
        "named Metal timings: {missing:?}; {:?}",
        fixture.host.timing_stats()
    );
    let quality = fixture
        .report
        .lock()
        .expect("water report")
        .quality
        .as_ref()
        .map(|q| json!({"asked":q.asked.to_string(),"runs":q.runs.to_string()}));
    json!({
        "enabled":enabled, "capture":false, "frames":frames, "timing_refusals":missing,
        "quality":quality,"reconstruction":format!("{:?}",fixture.host.reconstruction()),
        "storage":fixture.host.storage_report(),
        "trace":weather.as_ref().map(|weather| trace_work(&fixture, weather)),
        "cloud_resources":weather.map_or_else(Vec::new, |weather| weather.resource_bytes())
    })
}

fn trace_work(fixture: &super::support::Fixture, weather: &thrum_clouds::WeatherInput) -> Value {
    use thrum_test_support::readback::{self, Mip};

    if let Some(front) = weather.front_report() {
        return json!({"active_extent":front.extent,"front_quality":front.quality,
            "parcels":front.parcels,"upload_bytes":front.upload_bytes,
            "rain":front.rain,"streaks":front.streaks});
    }
    let sky = weather.sky_products().expect("submitted sky");
    assert_eq!(sky.trace_stride, 1);
    let pixels = readback::texture(
        &fixture.device,
        &fixture.queue,
        &sky.fresh_front,
        Mip::level(0),
        ..,
    );
    let samples: Vec<_> = pixels
        .as_chunks::<8>()
        .0
        .iter()
        .map(|pixel| super::support::half_value(u16::from_le_bytes([pixel[4], pixel[5]])))
        .collect();
    let [width, height] = sky.active_extent;
    assert_eq!(samples.len(), (width * height) as usize);
    let rays = width * height;
    let nonempty = samples.iter().filter(|&&value| value > 0.0).count();
    json!({"rays":rays, "sampled_rays":nonempty,
        "samples_total":samples.iter().copied().map(f64::from).sum::<f64>()})
}

fn timings(sample: &FrameSample) -> Value {
    let gpu = sample.gpu_pass_ns.as_ref().expect("named Metal timings");
    let passes: Vec<_> = gpu
        .passes()
        .iter()
        .map(|pass| json!([pass.name.as_ref(), pass.nanoseconds / 1e6]))
        .collect();
    // Preserve the sum used by the sea cost tripwire. Concurrent passes
    // can overlap. Use the same span and names as the water proof driver.
    json!({"tick":sample.tick,"submission":sample.submission_order,
        "render_extent":sample.render_extent,
        "render_cpu_ms":sample.render_cpu.as_secs_f64()*1000.0,
        "whole_timed_gpu_ms":gpu.timed_pass_span_nanoseconds().map(|ns| ns/1e6),
        "gpu_ms":(gpu.sum()+sample.gpu_present_ns.unwrap_or(0.0))/1e6,
        "present_gpu_ms":sample.gpu_present_ns.map(|ns| ns/1e6),
        "passes_ms":passes})
}

fn primed(
    gpu: &thrum_test_support::Gpu,
    game: SkyGame,
    extent: [u32; 2],
) -> (Offscreen<SkyGame>, wgpu::Device) {
    let (device, queue, caps) = super::support::device(gpu);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut runtime =
        Offscreen::new(game, &device, &caps, &queue, extent).expect("ordinary game scene");
    runtime.set_timing_requested(false);
    thrum_test_support::wait::until(
        "ordinary cooked water scene",
        Duration::from_secs(40),
        || {
            runtime.step_at(Duration::ZERO).expect("warm-up frame");
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("warm-up completion");
            while runtime.completed().expect("warm-up completion").is_some() {}
            match runtime.game().content_status() {
                Some(ContentStatus::Drawn(_)) => Some(()),
                Some(ContentStatus::Failed(error)) => panic!("{error}"),
                _ => None,
            }
        },
    );
    if let Some(error) = pollster::block_on(validation.pop()) {
        panic!("invalid weather scene during warm-up {error}");
    }
    (runtime, device)
}

// Measure the ordinary game host under elapsed opportunities. Only the
// output texture substitutes for a drawable. Keep the CPU observer and
// optional GPU samples in memory until the measured interval has closed.
fn cadence(
    gpu: &thrum_test_support::Gpu,
    selection: Take,
    extent: [u32; 2],
    enabled: bool,
    timed: bool,
) -> Value {
    use thrum_app::offscreen::clock::{OpportunityClock, Timebase};

    let scene = selection.build(enabled);
    let game = super::support::proof_presentation(scene.game);
    let (mut runtime, device) = primed(gpu, game, extent);
    if std::env::var("THRUM_WATER_PRESENTATION").as_deref() == Ok("recipe") {
        super::support::require_recipe(runtime.host());
    }
    if let Ok(value) = std::env::var("THRUM_WATER_RENDER_SCALE") {
        let percent = value.parse::<u32>().expect("render scale");
        let scale = thrum_render::synthetic::RenderScale::STEPS
            .into_iter()
            .find(|s| s.percent() == percent)
            .expect("supported render scale");
        runtime
            .host_mut()
            .set_render_scale(scale)
            .expect("weather render scale");
    }
    runtime.set_timing_requested(timed);
    let seconds = std::env::var("THRUM_WEATHER_SECONDS")
        .map_or(4_u32, |s| s.parse().expect("measurement seconds"));
    assert!((1..=30).contains(&seconds));
    let warmup = Duration::from_secs(2);
    let end = warmup + Duration::from_secs(u64::from(seconds));
    let capacity = (seconds as usize + 2) * 120;
    let mut samples = Vec::with_capacity(capacity);
    let mut observations = Vec::with_capacity(capacity);
    let mut collect = |runtime: &mut Offscreen<SkyGame>| {
        while let Some(mut sample) = runtime.completed().expect("frame completion") {
            sample.detach_gpu_timing();
            samples.push(sample);
        }
    };
    let begin = Instant::now();
    let mut clock = OpportunityClock::new(begin, 120, Timebase::Elapsed).expect("120 Hz");
    loop {
        let request = clock.next_opportunity();
        if request.requested >= end {
            break;
        }
        let draw = runtime
            .step_at(request.scenario_time)
            .expect("ordinary step");
        let done = begin.elapsed();
        let submission = draw
            .submitted
            .then(|| runtime.last_submission().expect("submitted frame"));
        observations.push((request, done, draw.dropped_view, submission));
        collect(&mut runtime);
    }
    thrum_test_support::wait::until("timing readbacks", Duration::from_secs(30), || {
        device.poll(wgpu::PollType::Poll).expect("final completion");
        collect(&mut runtime);
        (runtime.pending_frames() == 0).then_some(())
    });
    let millis = |elapsed: Duration| elapsed.as_secs_f64() * 1000.;
    let calls=observations.iter().map(|(op,done,dropped,submission)|json!({
        "start_ms":millis(op.requested),"end_ms":millis(*done),
        "index":op.index,"skipped":op.skipped_before,"dropped":dropped,"submission":submission
    })).collect::<Vec<_>>();
    let frames=samples.iter().map(|sample|{
        let mut frame=if sample.gpu_pass_ns.is_some(){timings(sample)}else{
            json!({"tick":sample.tick,"submission":sample.submission_order,"render_extent":sample.render_extent,
                "render_cpu_ms":millis(sample.render_cpu)})
        };
        frame["wall_ms"]=json!(millis(sample.wall));
        frame["tick_cpu_ms"]=json!(millis(sample.tick_cpu));
        frame["timing_requested"]=json!(sample.timing_requested);
        frame["timing_fault"]=json!(sample.timing_fault);
        frame
    }).collect::<Vec<_>>();
    let weather = scene.weather.as_ref();
    let quality = scene
        .report
        .lock()
        .expect("quality")
        .quality
        .as_ref()
        .map(|q| json!({"asked":q.asked.to_string(),"runs":q.runs.to_string()}));
    json!({"enabled":enabled, "capture":false,"instrumented":timed,"clock":"elapsed-120",
         "warmup_ms":millis(warmup),"end_ms":millis(end),"calls":calls,"frames":frames,
         "quality":quality,"storage":runtime.host().storage_report(),
         "reconstruction":format!("{:?}",runtime.host().reconstruction()),
         "trace":weather.and_then(thrum_clouds::WeatherInput::front_report)
            .map(|r|json!({"active_extent":r.extent,"front_quality":r.quality,
                "streaks":r.streaks,"rain":r.rain,"upload_bytes":r.upload_bytes})),
         "cloud_resources":weather.map_or_else(Vec::new, thrum_clouds::WeatherInput::resource_bytes)
    })
}

fn capture(
    gpu: &thrum_test_support::Gpu,
    selection: Take,
    extent: [u32; 2],
    realtime: bool,
    enabled: bool,
    directory: &Path,
) -> Value {
    let scene = selection.build(enabled);
    let (mut runtime, device) = primed(gpu, scene.game, extent);
    runtime.enable_capture(1).expect("submitted tap");
    if let Take::Passage(take) = selection
        && !realtime
    {
        let mut record = passage(&mut runtime, &device, directory, scene.weather.as_ref());
        record["start"] = json!(take.start());
        record["forcing"] = json!(format!("{:?}", take.forcing()));
        return record;
    }
    if !realtime {
        runtime.step_at(Duration::ZERO).expect("held submission");
        let image =
            thrum_test_support::wait::until("held water frame", Duration::from_secs(30), || {
                device.poll(wgpu::PollType::Poll).expect("Metal readback");
                runtime.image().expect("submitted image")
            });
        std::fs::write(directory.join("water.rgba"), &image.rgba).expect("capture pixels");
        return json!({"images":[{"file":"water.rgba","submission":image.sample.submission_order,"tick":image.sample.tick,"time":0}]});
    }
    let reconstructor = format!("{:?}", runtime.host().resolved_reconstructor());
    let mut recording = capture_motion(&mut runtime, &device, directory);
    recording["reconstructor"] = json!(reconstructor);
    recording
}

fn capture_motion(
    runtime: &mut Offscreen<SkyGame>,
    device: &wgpu::Device,
    directory: &Path,
) -> Value {
    let spool = std::fs::File::create(directory.join("motion.spool.zst")).expect("lossless spool");
    let writer =
        ImageWriter::start(spool, 12, 4 << 30, SpoolEncoding::ZstdDelta).expect("lossless writer");
    let begin = Instant::now();
    let interval = Duration::from_millis(20_150);
    let mut submitted = 0;
    let mut frames = Vec::new();
    let mut next = Duration::ZERO;
    loop {
        let elapsed = begin.elapsed();
        if elapsed >= next {
            submitted += usize::from(
                runtime
                    .step_at(elapsed)
                    .expect("live water frame")
                    .submitted,
            );
            next = elapsed + Duration::from_millis(34);
        }
        drain(runtime, device, &writer, &mut frames);
        if elapsed >= interval {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    thrum_test_support::wait::until("all submitted images", Duration::from_secs(30), || {
        drain(runtime, device, &writer, &mut frames);
        (frames.len() >= submitted).then_some(())
    });
    let written = writer
        .finish(Duration::from_secs(60))
        .expect("encoded interval");
    assert_eq!(runtime.omissions(), 0);
    let span = frames.last().expect("last frame")["elapsed"]
        .as_f64()
        .expect("elapsed")
        - frames.first().expect("first frame")["elapsed"]
            .as_f64()
            .expect("elapsed");
    assert!(span >= 20.0, "submitted only {span}s");
    assert_eq!(written.frames, frames.len() as u64);
    json!({"frames":frames,"hashes":written.frame_hashes,"encoding":"ZstdDelta",
        "omissions":runtime.omissions(),"observation_seconds":begin.elapsed().as_secs_f64()})
}

fn drain(
    runtime: &mut Offscreen<SkyGame>,
    device: &wgpu::Device,
    writer: &ImageWriter,
    frames: &mut Vec<Value>,
) {
    device.poll(wgpu::PollType::Poll).expect("Metal poll");
    while runtime.completed().expect("completed frame").is_some() {}
    while let Some(image) = writer.recycled() {
        runtime.recycle(image);
    }
    while let Some(image) = runtime.image().expect("water output") {
        let elapsed = image.sample.observation.as_secs_f64();
        let submission = image.sample.submission_order;
        if let Some(previous) = frames.last() {
            assert_eq!(
                previous["submission"].as_u64().expect("serial") + 1,
                submission
            );
        }
        frames.push(
            json!({"elapsed":elapsed,"submission":submission,"tick":image.sample.tick,
            "phase":image.sample.display_phase, "interpolating":image.sample.clock_interpolating}),
        );
        assert!(
            writer.submit(image).is_none(),
            "water image writer exhausted"
        );
    }
}

// Step through every weather tick. The output may be a pipe to the video
// encoder. Only one image is outstanding, independent of the take's length.
fn passage(
    runtime: &mut Offscreen<SkyGame>,
    device: &wgpu::Device,
    directory: &Path,
    weather: Option<&thrum_clouds::WeatherInput>,
) -> Value {
    use std::io::Write;
    let setting =
        |key| std::env::var(key).map_or(1_u32, |s| s.parse().expect("frame count or step"));
    let count = setting("THRUM_WEATHER_FRAMES");
    let step = setting("THRUM_WEATHER_TICKS");
    assert!((1..=21601).contains(&count) && (1..=3600).contains(&step));
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut raw = std::fs::File::create(directory.join("passage.rgba")).expect("raw stream");
    let mut frames = Vec::new();
    for index in 0..count {
        let tick = u64::from(index) * u64::from(step);
        let now = Duration::from_nanos(16_666_667 * tick);
        let draw = runtime.step_at(now).expect("passage");
        assert!(draw.submitted, "frame {index}");
        let image =
            thrum_test_support::wait::until("weather image", Duration::from_secs(30), || {
                device.poll(wgpu::PollType::Poll).expect("Metal readback");
                while runtime.completed().expect("completion").is_some() {}
                runtime.image().expect("passage image")
            });
        let sample = &image.sample;
        assert_eq!(sample.tick, tick);
        let clouds = weather.map(|input| {
            let report = input.front_report().expect("submitted weather");
            let mut receipt = json!({"quality":report.quality,"extent":report.extent,"parcels":report.parcels,
                "eye_rain":report.rain,"streaks":report.streaks,"uploaded":report.upload_bytes});
            if let Some(peak) = report.ground_peak {
                receipt["ground_peak"] = json!(peak);
                receipt["air_wakes"] = json!(report.air_wakes);
            }
            receipt
        });
        raw.write_all(&image.rgba).expect("weather pixels");
        frames.push(json!({"tick":sample.tick,"phase":sample.display_phase,
            "submission":sample.submission_order,"clouds":clouds,
            "exposure_words":image.exposure_gpu_words.expect("weather exposure readback")}));
        runtime.recycle(image);
    }
    if let Some(error) = pollster::block_on(validation.pop()) {
        panic!("invalid weather recording {error}");
    }
    assert_eq!(runtime.omissions(), 0);
    json!({"frames":frames,"omissions":0,
         "reconstructor":format!("{:?}", runtime.host().resolved_reconstructor())})
}
