//! Inspect the Ground layer where its result enters colour composition and reconstruction.

use super::{
    EXTENT, Occluder, composed_channel, fixture::Host, output_texture, stop_channel,
    submitted_linear,
};
use std::{
    sync::{Arc, atomic::AtomicU32},
    time::Duration,
};
use thrum_cloud_model::Parameters;
use thrum_render::{
    present::SurfaceProfile,
    runtime::{CaptureLimits, FrameConfig, SurfaceOutput},
    synthetic::CaptureSource,
};
use thrum_test_support::{
    Opened, Profile, Restriction,
    readback::{self, Mip},
};
use v1_game::{
    CloudSelection, GameHost, GameSetup, GroundWeather, SceneCamera, clouds::WeatherPreset,
};

fn open(label: &str) -> Option<Opened> {
    thrum_test_support::open(
        label,
        Some(wgpu::Backend::Metal),
        Profile::Portable,
        &Restriction::default(),
    )
}

fn prepare(gpu: &Opened, setup: GameSetup, extent: [u32; 2], view: &wgpu::Texture) -> Host {
    pollster::block_on(setup.prepare(
        &gpu.device,
        &gpu.queue,
        &gpu.capabilities,
        FrameConfig {
            render_extent: extent,
            surface: Some(SurfaceProfile {
                format: view.format(),
                extent,
            }),
        },
    ))
    .expect("V1 cloud profile")
}

fn read(gpu: &Opened, texture: &wgpu::Texture) -> Vec<u8> {
    readback::texture(&gpu.device, &gpu.queue, texture, Mip::level(0), ..)
}

#[cfg(target_os = "macos")]
fn half(bytes: &[u8], pixel: usize, channel: usize) -> f32 {
    let offset = pixel * 8 + channel * 2;
    half::f16::from_le_bytes([bytes[offset], bytes[offset + 1]]).to_f32()
}

fn submit(host: &mut Host, output: &SurfaceOutput<'_>, milliseconds: u64) {
    assert!(
        host.drive(Duration::from_millis(milliseconds), Some(output))
            .expect("drive frame")
            .submitted
    );
}

fn retire(gpu: &Opened, host: &mut Host) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("Metal completion");
    while host.poll_completed().expect("frame report").is_some() {}
}

#[cfg(target_os = "macos")]
fn solar_transmission(gpu: &Opened) {
    // At this resolution the clear disc covers more than one sample.
    // Compare the clear disc with the same line of sight under the core.
    let extent = [320, 180];
    let drawable = output_texture(&gpu.device, extent);
    let view = drawable.create_view(&wgpu::TextureViewDescriptor::default());
    let output = SurfaceOutput {
        view: &view,
        extent,
    };
    // Same camera, Sun and field. At the early tick the line is still
    // offshore. At the later tick it fills the view including the solar disc.
    let contrast = |age, spatial: bool| {
        let mut host = prepare(
            gpu,
            GameSetup {
                clouds: CloudSelection::Front,
                cloud_initial_time: age,
                #[cfg(feature = "proving")]
                haze: spatial.then(thrum_render::atmosphere::Aerosol::default),
                cloud_weather: Parameters {
                    wind: [0.0; 2],
                    coverage: 0.9,
                    kind: 1.0,
                    time_scale: 1.0,
                    tower: None,
                },
                ..GameSetup::default()
            },
            extent,
            &drawable,
        );
        host.set_scene_camera(
            SceneCamera::perspective(
                [0.0, 241.92517, 16.0],
                [0.0, 241.92517, 15.0],
                1.0,
                0.1,
                4000.0,
            )
            .expect("level view"),
        )
        .expect("camera");
        host.set_camera_yaw((-52.0_f32).to_radians())
            .expect("Sun bearing");
        host.set_camera_pitch(33.0_f32.to_radians())
            .expect("Sun elevation");
        host.set_time_of_day(15.0 / 24.0).expect("afternoon");
        host.enable_submitted_capture_from(1, CaptureLimits::default(), CaptureSource::SceneLinear)
            .expect("pre-tone capture");
        submit(&mut host, &output, 0);
        let image = submitted_linear(&mut host, &gpu.device);
        assert_eq!(host.view_volume_storage().is_some(), spatial);
        let meter = image.exposure_gpu_words.expect("front meter");
        assert_eq!(meter[4] & 0b1100, 0, "valid and metered");
        let mut bright = 0.0_f32;
        let mut sum = 0.0;
        // A disc-sized hot spot must stand out even against the surrounding
        // bright clear sky. The same small region is diffuse under the core.
        for y in 40..140 {
            for x in 110..210 {
                let v = composed_channel(&image, x, y, 1);
                assert!(v.is_finite() && v >= 0.0);
                bright = bright.max(v);
                sum += v;
            }
        }
        retire(gpu, &mut host);
        assert!(sum > 0.0);
        (bright * 10_000.0 / sum, meter)
    };
    let (clear, _) = contrast(60.0, false);
    let (covered, meter) = contrast(1380.0, false);
    let ev = f32::from_bits(meter[2]);
    assert!(ev.is_finite());
    #[cfg(feature = "proving")]
    {
        let (shadowed, local) = contrast(1380.0, true);
        assert!(
            shadowed < 4.0,
            "disc leaked through the core with spatial shadows"
        );
        // The integration of in-scattered light changes. The same aerosol
        // and incident illumination must give the same display adaptation.
        let lux = f32::from_bits(meter[3]);
        assert!((f32::from_bits(local[3]) - lux).abs() < 0.005 * lux);
        assert!(
            (f32::from_bits(local[2]) - ev).abs() < 0.01,
            "{meter:?} vs {local:?}"
        );
    }
    assert!(clear > 15.0, "missing clear Sun, contrast {clear}");
    assert!(
        covered < 4.0,
        "disc leaked through the core, contrast {covered}"
    );
}

#[test]
fn sky_and_ground_allocate_their_declared_stops() {
    let Some(gpu) = open("Sky and Ground layer storage") else {
        return;
    };
    let drawable = output_texture(&gpu.device, EXTENT);
    let view = drawable.create_view(&wgpu::TextureViewDescriptor::default());
    let output = SurfaceOutput {
        view: &view,
        extent: EXTENT,
    };
    for (clouds, layers) in [
        (CloudSelection::Sky, 4),
        (CloudSelection::Ground(GroundWeather::Clear), 4),
    ] {
        let mut host = prepare(
            &gpu,
            GameSetup {
                clouds,
                cloud_weather: WeatherPreset::Fair.parameters(),
                ..GameSetup::default()
            },
            EXTENT,
            &drawable,
        );
        submit(&mut host, &output, 0);
        let first = host.cloud_sky_products().expect("layer");
        retire(&gpu, &mut host);
        submit(&mut host, &output, 17);
        let other = host.cloud_sky_products().expect("other history side");
        for texture in [
            &first.fresh_transport,
            &first.fresh_front,
            &first.transport,
            &first.front,
            &other.transport,
            &other.front,
        ] {
            assert_eq!(
                [texture.width(), texture.height()],
                EXTENT.map(|n| n.div_ceil(2))
            );
            assert_eq!(texture.depth_or_array_layers(), layers);
        }
        assert_ne!(
            first.transport, other.transport,
            "both history sides were read"
        );
        retire(&gpu, &mut host);
    }
}

#[test]
fn inside_upper_cloud_compose_interpolates_only_sky_stops() {
    let Some(gpu) = open("whole-ray interpolation beside foreground depth") else {
        return;
    };
    let drawable = output_texture(&gpu.device, EXTENT);
    let view = drawable.create_view(&wgpu::TextureViewDescriptor::default());
    let output = SurfaceOutput {
        view: &view,
        extent: EXTENT,
    };
    for edge in [17, 18] {
        let mut host = prepare(
            &gpu,
            GameSetup {
                clouds: CloudSelection::Ground(GroundWeather::Clear),
                cloud_weather: Parameters {
                    wind: [0.0; 2],
                    ..WeatherPreset::Overcast.parameters()
                },
                ..GameSetup::default()
            },
            EXTENT,
            &drawable,
        );
        host.set_game_contribution(Box::new(Occluder {
            position: Arc::new(AtomicU32::new(edge)),
            pipeline: None,
        }))
        .expect("foreground edge");
        // Keep the sky ray in the layer beyond the view-volume handover so
        // the far transport still distinguishes a sky tap from the 3 m stop.
        host.set_scene_camera(
            SceneCamera::perspective([0.0, 1500.0, 0.0], [0.0, 1500.0, -100.0], 0.35, 0.1, 4000.0)
                .expect("inside upper cloud"),
        )
        .expect("camera");
        host.enable_submitted_capture_from(1, CaptureLimits::default(), CaptureSource::SceneLinear)
            .expect("pre-tone capture");
        submit(&mut host, &output, 0);
        let sky = host.cloud_sky_products().expect("traced stops");
        let transport = read(&gpu, &sky.fresh_transport);
        let metadata = read(&gpu, &sky.fresh_front);
        let image = submitted_linear(&mut host, &gpu.device);
        for x in 16..edge {
            let y = 8;
            let base_x = (x - 1) / 2;
            let blend_x = if x % 2 == 0 { 0.75 } else { 0.25 };
            let mut total = [0.0; 4];
            let mut weights = 0.0;
            let mut invalid = 0.0;
            for (ty, wy) in [(3u32, 0.25), (4, 0.75)] {
                for (tx, wx) in [(base_x, 1.0 - blend_x), (base_x + 1, blend_x)] {
                    let weight = wx * wy;
                    let channel = |bytes, slot: u32, lane| {
                        stop_channel(bytes, EXTENT, 2 * tx + slot % 2, 2 * ty + slot / 2, lane)
                    };
                    // The fixture writes zero depth to the left of the edge. Derive
                    // tap eligibility from that geometry, independent of the shader.
                    // A block of sky alone has one whole ray, and no stops for its other pixels.
                    let whole = channel(&metadata, 0, 3) < 0.0;
                    // Nothing lies before the land of a marked block, and its transport is not written.
                    let clear = channel(&metadata, 0, 0) < 0.0;
                    if tx * 2 < edge {
                        assert_eq!(whole, tx * 2 + 1 < edge);
                        assert!(channel(&metadata, 0, 3) <= 0.0);
                        for (lane, value) in (0..4).zip(&mut total) {
                            *value += weight * channel(&transport, 0, lane);
                        }
                        weights += weight;
                    } else {
                        assert!(clear || channel(&metadata, 0, 3) > 0.0);
                    }
                    let last = channel(&transport, if whole { 0 } else { 3 }, 3);
                    invalid += weight * if clear { 1.0 } else { last };
                }
            }
            let expected = total.map(|value| value / weights);
            let t = expected[3];
            assert!(t < 0.8, "the sky ray must contain far cloud: {t}");
            let background = [0.125_f32, 0.25, 0.5, 0.0];
            for (lane, (scatter, behind)) in (0..4).zip(expected.into_iter().zip(background)) {
                let prediction = behind.mul_add(t, scatter);
                let actual = composed_channel(&image, x, y, lane);
                // Blending and capture each round to the scene's half-float storage.
                let tolerance = 0.002_f32.max(0.001 * prediction.abs());
                assert!(
                    (actual - prediction).abs() < tolerance,
                    "edge {edge}, {x},{y} channel {lane}: composed {actual}, expected {prediction} ({weights} eligible weight)"
                );
            }
            if x + 1 == edge {
                assert!((invalid - t).abs() > 0.1, "fixture detects a surface tap");
            }
        }
        retire(&gpu, &mut host);
    }
    // Check the opposite end of the same transmission contract with
    // the real sky behind the cloud. Half-float tolerances for a dim
    // background would miss a leak over the solar disc.
    #[cfg(target_os = "macos")]
    solar_transmission(&gpu);
}

#[cfg(target_os = "macos")]
const REACTIVE_EXTENT: [u32; 2] = [96, 64];
#[cfg(target_os = "macos")]
const REACTIVE_EYE: [f32; 3] = [0.0, 40.0, 0.0];
// A block of pixels shares its stops, so one pixel's mask holds a little of its neighbours'.
#[cfg(target_os = "macos")]
const MASK_TOLERANCE: f32 = 0.05;
#[cfg(target_os = "macos")]
const CHANGE_STEP: f32 = 0.08;

#[cfg(target_os = "macos")]
struct ReactiveFrame {
    stops: Vec<u8>,
    fronts: Vec<u8>,
    raster: glam::Mat4,
    mask_and_depth: Vec<u8>,
    history: bool,
}

#[cfg(target_os = "macos")]
impl ReactiveFrame {
    fn pixels() -> impl Iterator<Item = (u32, u32)> {
        (2..REACTIVE_EXTENT[1] - 2).flat_map(|y| (2..REACTIVE_EXTENT[0] - 2).map(move |x| (x, y)))
    }

    fn transmittance(&self, pixel: (u32, u32)) -> f32 {
        self.stop(&self.stops, pixel, 3)
    }

    /// One channel at a pixel's stop. A block of sky alone keeps one whole ray, in its first.
    fn stop(&self, of: &[u8], (x, y): (u32, u32), channel: u32) -> f32 {
        let first = (x / 2 * 2, y / 2 * 2);
        let whole = stop_channel(&self.fronts, REACTIVE_EXTENT, first.0, first.1, 3) < 0.0;
        let (x, y) = if whole { first } else { (x, y) };
        stop_channel(of, REACTIVE_EXTENT, x, y, channel)
    }

    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "test texel coordinates are bounded by the small render extent"
    )]
    fn without_wind_history(&self, prior: &Self, (x, y): (u32, u32)) -> Option<f32> {
        let extent = glam::Vec2::new(REACTIVE_EXTENT[0] as f32, REACTIVE_EXTENT[1] as f32);
        let uv = glam::Vec2::new((x / 2 * 2 + 1) as f32, (y / 2 * 2 + 1) as f32) / extent;
        let eye = glam::Vec3::from_array(REACTIVE_EYE);
        let far = self.raster.inverse()
            * glam::Vec4::new(uv.x.mul_add(2.0, -1.0), uv.y.mul_add(-2.0, 1.0), 0.0, 1.0);
        let ray = (far.truncate() / far.w - eye).normalize();
        let front = self.stop(&self.fronts, (x, y), 0);
        let clip = prior.raster * (eye + ray * (1000.0 * front)).extend(1.0);
        let old_uv = clip.truncate().truncate() / clip.w * glam::Vec2::new(0.5, -0.5) + 0.5;
        let grid = old_uv * extent * 0.5 - 0.5;
        let base = grid.floor();
        let f = grid - base;
        if clip.w <= 0.0 || base.min_element() < 0.0 || (base + 1.0).cmpge(extent * 0.5).any() {
            return None;
        }
        let mut result = 0.0;
        for (dx, wx) in [(0, 1.0 - f.x), (1, f.x)] {
            for (dy, wy) in [(0, 1.0 - f.y), (1, f.y)] {
                let pixel = (2 * (base.x as u32 + dx), 2 * (base.y as u32 + dy));
                if !prior.sky(pixel) {
                    return None;
                }
                result += wx * wy * prior.transmittance(pixel);
            }
        }
        Some(result)
    }

    fn sky(&self, (x, y): (u32, u32)) -> bool {
        half(
            &self.mask_and_depth,
            (y * REACTIVE_EXTENT[0] + x) as usize,
            1,
        )
        .abs()
            < f32::EPSILON
    }

    fn mask(&self, (x, y): (u32, u32)) -> f32 {
        half(
            &self.mask_and_depth,
            (y * REACTIVE_EXTENT[0] + x) as usize,
            0,
        )
    }
}

#[cfg(target_os = "macos")]
fn reactive_frame(
    gpu: &Opened,
    host: &mut Host,
    output: &SurfaceOutput<'_>,
    time: u64,
) -> ReactiveFrame {
    submit(host, output, time);
    let stops = host.cloud_sky_products().expect("submitted layer");
    let witness = host
        .submitted_temporal_witness()
        .expect("submitted reconstruction inputs");
    let frame = ReactiveFrame {
        stops: read(gpu, &stops.transport),
        fronts: read(gpu, &stops.front),
        raster: glam::Mat4::from_cols_array_2d(&stops.raster_view_projection),
        mask_and_depth: read(gpu, witness),
        history: stops.history_valid,
    };
    retire(gpu, host);
    frame
}

#[cfg(target_os = "macos")]
fn reactive_fixture(
    gpu: &Opened,
    ground: GroundWeather,
    weather: Parameters,
) -> (Host, wgpu::Texture, wgpu::TextureView) {
    let drawable = output_texture(&gpu.device, REACTIVE_EXTENT);
    let view = drawable.create_view(&wgpu::TextureViewDescriptor::default());
    let mut host = prepare(
        gpu,
        GameSetup {
            clouds: CloudSelection::Ground(ground),
            cloud_weather: weather,
            reconstruction: v1_game::GameReconstruction::Taau,
            display_overlay: thrum_render::synthetic::DisplayOverlay::TemporalInputs,
            ..GameSetup::default()
        },
        REACTIVE_EXTENT,
        &drawable,
    );
    host.set_scene_camera(
        SceneCamera::perspective([0.0, 40.0, 0.0], [0.0, 1600.0, -3000.0], 0.9, 0.1, 4000.0)
            .expect("cloud edges in sky"),
    )
    .expect("camera");
    (host, drawable, view)
}

#[cfg(target_os = "macos")]
fn partial(frame: &ReactiveFrame, pixel: (u32, u32)) -> bool {
    frame.sky(pixel) && (0.25..0.75).contains(&frame.transmittance(pixel))
}

#[test]
#[cfg(target_os = "macos")]
fn reactive_mask_distinguishes_held_reset_and_changing_clouds() {
    let Some(gpu) = open("Ground sky reactive coverage at the reconstructor") else {
        return;
    };
    let held_parameters = Parameters {
        wind: [0.0; 2],
        time_scale: 1.0,
        ..WeatherPreset::Fair.parameters()
    };
    let (mut held, _drawable, view) = reactive_fixture(&gpu, GroundWeather::Clear, held_parameters);
    held.set_game_quality_knob("cloud refresh exponent", 0)
        .expect("every pixel fresh in every frame");
    let output = SurfaceOutput {
        view: &view,
        extent: REACTIVE_EXTENT,
    };
    let opaque_frames =
        [0, 17, 34, 51, 68].map(|time| reactive_frame(&gpu, &mut held, &output, time));
    let opaque = ReactiveFrame::pixels()
        .filter(|&(x, y)| {
            (4..REACTIVE_EXTENT[0] - 4).contains(&x) && (4..REACTIVE_EXTENT[1] - 4).contains(&y)
        })
        .find(|&p @ (x, y)| {
            opaque_frames.iter().all(|frame| {
                [p, (x - 4, y), (x + 4, y), (x, y - 4), (x, y + 4)]
                    .into_iter()
                    .all(|q| frame.sky(q) && frame.transmittance(q) <= 0.005)
            })
        })
        .expect("one held opaque sky interior throughout the five frames");
    for frame in &opaque_frames[1..] {
        assert!(frame.history);
        assert!(
            frame.mask(opaque) <= MASK_TOLERANCE,
            "steady opaque sky {opaque:?}: {}",
            frame.mask(opaque)
        );
    }
    held.set_game_quality_knob("cloud refresh exponent", 1)
        .expect("reset only the layer");
    let reset = reactive_frame(&gpu, &mut held, &output, 85);
    assert!(!reset.history);
    let pixel = ReactiveFrame::pixels()
        .find(|&p| partial(&reset, p))
        .expect("partial cloud after layer reset");
    assert!((reset.mask(pixel) - (1.0 - reset.transmittance(pixel))).abs() <= MASK_TOLERANCE);

    held.edit_cloud_weather_for_test(Parameters {
        coverage: 0.85,
        ..held_parameters
    });
    let mut prior = reset;
    let mut changed = false;
    for time in (102..=306).step_by(17) {
        let frame = reactive_frame(&gpu, &mut held, &output, time);
        assert!(frame.history);
        let sample = ReactiveFrame::pixels()
            .filter(|&p| partial(&frame, p))
            .find_map(|p| {
                let opacity = 1.0 - frame.transmittance(p);
                let old = frame.without_wind_history(&prior, p)?;
                let difference = (frame.transmittance(p) - old).abs();
                (difference > CHANGE_STEP).then_some((p, opacity, difference))
            });
        if let Some((p, opacity, difference)) = sample {
            let actual = frame.mask(p);
            let expected = opacity * difference;
            assert!(
                actual > MASK_TOLERANCE
                    && actual < opacity
                    && (actual - expected).abs() <= MASK_TOLERANCE,
                "changed sky at {p:?}: mask {actual}, opacity {opacity}, expected {expected}"
            );
            changed = true;
        }
        if changed {
            break;
        }
        prior = frame;
    }
    assert!(
        changed,
        "a partial stationary cloud must write opacity times the transmittance change"
    );
}

#[test]
#[cfg(target_os = "macos")]
fn reactive_mask_tracks_the_drifting_cloud_history() {
    let Some(gpu) = open("Ground sky reactive coverage with moving weather") else {
        return;
    };
    let weather = Parameters {
        wind: [40.0, 0.0],
        time_scale: 60.0,
        ..WeatherPreset::Fair.parameters()
    };
    let (mut wind, _drawable, view) = reactive_fixture(&gpu, GroundWeather::Clear, weather);
    let output = SurfaceOutput {
        view: &view,
        extent: REACTIVE_EXTENT,
    };
    let mut prior = reactive_frame(&gpu, &mut wind, &output, 0);
    let mut followed_wind = false;
    for time in (17..=170).step_by(17) {
        let frame = reactive_frame(&gpu, &mut wind, &output, time);
        assert!(frame.history);
        followed_wind |= ReactiveFrame::pixels()
            .filter(|&p| partial(&frame, p) && prior.sky(p))
            .any(|p| {
                let current = frame.transmittance(p);
                let same_screen = (current - prior.transmittance(p)).abs();
                same_screen > CHANGE_STEP
                    && frame
                        .without_wind_history(&prior, p)
                        .is_some_and(|without_wind| {
                            let unadvected = (current - without_wind).abs();
                            unadvected > CHANGE_STEP
                                && frame.mask(p)
                                    < 0.5 * (1.0 - current) * same_screen.min(unadvected)
                        })
            });
        if followed_wind {
            break;
        }
        prior = frame;
    }
    assert!(
        followed_wind,
        "drifting edge must retain less than half the same-screen difference"
    );
}

/// The reconstructor drops its history where the mask is high, so an age that reached the mask
/// would make every tree top flicker against a still sky.
#[test]
#[cfg(target_os = "macos")]
fn a_held_sky_beside_land_leaves_the_reactive_mask_near_zero() {
    const EDGE: u32 = 47;
    const CLOSED: u64 = 5000;
    let Some(gpu) = open("Ground sky reactive coverage beside land") else {
        return;
    };
    // The forest's clouds are plumes, whose mask is filtered over the blocks round a pixel. At a
    // clock's own rate, because a time-lapse keeps no stop from picture to picture.
    let weather = Parameters {
        wind: [0.0; 2],
        time_scale: 1.0,
        ..WeatherPreset::Overcast.parameters()
    };
    let (mut host, _drawable, view) = reactive_fixture(&gpu, GroundWeather::ForestMist, weather);
    // The forest starts from its own clear air.
    host.edit_cloud_weather_for_test(weather);
    host.set_game_quality_knob("cloud refresh exponent", 1)
        .expect("a stride of two");
    host.set_game_contribution(Box::new(Occluder {
        position: Arc::new(AtomicU32::new(EDGE)),
        pipeline: None,
    }))
    .expect("land right of the edge");
    let output = SurfaceOutput {
        view: &view,
        extent: REACTIVE_EXTENT,
    };
    // The edited weather comes over the valley in a few seconds.
    for time in (0..CLOSED).step_by(17) {
        host.advance_without_rendering(Duration::from_millis(time))
            .expect("weather tick");
    }
    let mut prior = None;
    let mut oldest = 0.0_f32;
    for time in (CLOSED..=CLOSED + 136).step_by(17) {
        let frame = reactive_frame(&gpu, &mut host, &output, time);
        let Some(before) = prior.replace(frame) else {
            continue;
        };
        let frame = prior.as_ref().expect("this frame");
        assert!(frame.history);
        for y in 4..REACTIVE_EXTENT[1] - 4 {
            // Clouds as thick here as they were, over every block that the filter reads.
            let seen = [&before, frame].into_iter().flat_map(|frame| {
                [y - 2, y, y + 2].into_iter().flat_map(move |y| {
                    [EDGE - 5, EDGE - 3, EDGE - 1].map(|x| frame.transmittance((x, y)))
                })
            });
            let [least, most] = seen.fold([1.0_f32, 0.0], |[least, most], through| {
                [least.min(through), most.max(through)]
            });
            if most - least > 0.05 || most > 0.9 {
                continue;
            }
            let mixed = (EDGE - 1, y);
            assert_eq!(
                frame.stop(&frame.fronts, mixed, 3),
                0.0,
                "sky in a mixed block"
            );
            oldest = oldest.max(frame.stop(&frame.fronts, mixed, 2).floor());
            for x in EDGE - 3..EDGE {
                assert!(frame.sky((x, y)));
                let mask = frame.mask((x, y));
                assert!(mask < 0.02, "held sky at {x},{y}, {time} ms: {mask}");
            }
        }
    }
    assert!(oldest >= 1.0, "a cloudy block out of turn: {oldest}");
}
