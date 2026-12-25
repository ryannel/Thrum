//! Low Sun over a cooked wooded ridge. Run ridge.py first and set THRUM_ASSET_STORE=tmp/ridge/store.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    macos::run()
}

#[cfg(not(target_os = "macos"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    Err("this example requires macOS Metal".into())
}

#[cfg(target_os = "macos")]
mod shared {
    use std::{
        error::Error,
        sync::{Arc, Mutex},
        time::Duration,
    };
    use thrum_app::sky::{
        Camera, ContentStatus, Controls, CookedMaterial, Look, MeshPlacement, SkyGame,
    };
    use thrum_cloud_model::{
        Affinity, Fog, Ground, GroundProfile, GroundState, Parameters, Profile, State, Surface,
        SurfacePoint, Type,
    };
    use thrum_clouds::{
        GroundConfig, Shade, ShadeConfig, SkyProfile, SunLevel, SunProfile, WeatherProfile,
    };
    use thrum_render::atmosphere::Aerosol;
    use thrum_sea_model::{Cascade, Spectrum};
    use thrum_water::Water;
    use thrum_water_model::{Bed, Body, BodyKind, Map, Stage};
    pub(super) type Failure = Box<dyn Error>;

    fn ridge_heights() -> Vec<f64> {
        let mut heights = Vec::with_capacity(129 * 129);
        for j in 0..129 {
            for i in 0..129 {
                let x = f64::from(5 * i - 320);
                let z = f64::from(5 * j - 500);
                let crest = 33. + 4. * (x / 32.).sin() - 25. * (-((x - 76.) / 22.).powi(2)).exp();
                let y = crest * (-((z + 305.) / 69.).powi(2)).exp()
                    + 1.1 * (x / 32.).sin()
                    + 0.6 * (z / 21.).sin();
                heights.push(y);
            }
        }
        heights
    }

    fn push_crossing_trunks(meshes: &mut Vec<MeshPlacement>) {
        // Place a slender near pine trunk + overhanging branches (z = -6.5 m)
        // and a mid pine (z = -15 m) inside live ground fog flanking the open
        // gap at x = 76, leaving the misty inlet and distant wooded ridge visible.
        for (pos, scale, yaw, tint) in [
            ([73.6_f32, 1.2, -6.5], 1.6_f32, 25.0_f32, 0.25_f32),
            ([79.5, 0.4, -15.0], 2.6, 145.0, 0.22),
        ] {
            meshes.push(
                MeshPlacement::new("pine", "white")
                    .at(pos)
                    .scale(scale)
                    .yaw_degrees(yaw)
                    .material(CookedMaterial {
                        base_colour: [0.05 * tint, 0.105 * tint, 0.056 * tint, 1.],
                        roughness: 0.95,
                        metalness: 0.,
                    }),
            );
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded terrain coordinates submitted as f32"
    )]
    pub(super) fn scene(
        amount: f64,
        forest: bool,
        crossing: bool,
    ) -> Result<(SkyGame, thrum_clouds::WeatherInput), Failure> {
        let heights = ridge_heights();
        let origin = [-320., -500.];
        let nodes = heights
            .iter()
            .map(|&ground| SurfacePoint {
                ground,
                water: (ground < 0.7).then_some(0.7),
            })
            .collect::<Vec<_>>();
        let surface = Surface::new(origin, [129; 2], 5., 3000., &nodes)?;
        let bed = Bed::new(origin, 5., [129; 2], heights).map_err(|e| format!("{e:?}"))?;
        let map = Map::prepare(
            bed,
            vec![Body {
                kind: BodyKind::Sea,
                name: "inlet".into(),
                level: 0.7,
                stage: Stage {
                    min: 0.,
                    max: 0.,
                    value: 0.,
                },
                fetch: 100.,
                gains: [1.; 4],
            }],
            thrum_water_model::Profile {
                margin_height: 1.,
                swash_ratio: 0.7,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        let water = Water::new(
            Arc::new(Mutex::new(map)),
            0,
            Spectrum {
                long: Vec::new(),
                cascades: [
                    Cascade::new(160., &[])?,
                    Cascade::new(
                        37.,
                        &[(4, 3, 0.024, 0.8), (-3, 6, 0.016, 1.3), (7, -5, 0.011, 2.4)],
                    )?,
                    Cascade::new(
                        9.,
                        &[
                            (5, 2, 0.005, 0.),
                            (3, -7, 0.004, 2.),
                            (-8, 1, 0.003, 0.1),
                            (9, 6, 0.002, 2.5),
                            (-5, 11, 0.001, 1.1),
                        ],
                    )?,
                ],
                tail_slope_variance: 0.,
            },
            thrum_water::Profile {
                caustics: true,
                ..Default::default()
            },
        )?;
        let mut meshes = vec![MeshPlacement::new("ridge", "soil")];
        for i in 1..900 {
            let x = f64::from((i * 137 + i * i * 19) % 3891) / 10. - 194.;
            let z = -f64::from(450 + (i * 83 + i * i * 7) % 2911) / 10.;
            // Fill the view corridor across near, mid and ridge depths for the
            // forest crossing. Retain the wide scene for diagnostic profiles.
            let (x, z) = if forest { (x * 0.72 + 42., z) } else { (x, z) };
            let y = surface.sample([x, z])[0];
            let clear_diagnostic = !forest && x.abs() < 4. && z > -252.;
            let clear_gap = (x - 76.).abs() < if forest { 11. } else { 8. };
            if y < 0.8 || clear_diagnostic || clear_gap {
                continue;
            }
            let size = 2.0 + (i % 31) as f32 * 0.084;
            let tint = if forest {
                0.19 + (i % 13) as f32 * 0.024
            } else {
                1.
            };
            meshes.push(
                MeshPlacement::new("pine", "white")
                    .at([x as f32, y as f32 - 0.3, z as f32])
                    .scale(size)
                    .yaw_degrees((i % 360) as f32)
                    .material(CookedMaterial {
                        base_colour: [0.05 * tint, 0.105 * tint, 0.056 * tint, 1.],
                        roughness: 0.95,
                        metalness: 0.,
                    }),
            );
        }
        if crossing {
            push_crossing_trunks(&mut meshes);
        }
        let fog = Ground::new(
            GroundProfile {
                shore_margin: 4.,
                calm: [2., 8.],
                twilight: [-6., 10.],
                cooling_seconds: 10800.,
                warming_seconds: 3600.,
            },
            vec![Fog {
                liquid_water: 0.000_067,
                droplet_radius: 10e-6,
                depth: if forest || crossing { 18. } else { 16. },
                softness: if forest || crossing { 7. } else { 6. },
                depression: 0.,
                pooling: 0.,
                drifting: false,
                affinity: Affinity::Any,
                centre: if forest && !crossing {
                    [20., -245.]
                } else {
                    [20., -140.]
                },
                radius: if forest && !crossing {
                    [280., 135.]
                } else {
                    [450., 450.]
                },
                noise: 0.25,
                noise_scale: 45.,
                radiative: false,
            }],
        )?;
        let shade = Shade::new(profile())?
            .with_sky_following_extent(SkyProfile {
                extent: [64, 36],
                step: 15.,
                light_samples: 3,
                refresh_stride: 1,
            })?
            .with_ground(GroundConfig {
                surface: Arc::new(surface),
                fog: Arc::new(fog),
            });
        let tap = shade.input();
        let publication = tap.publisher();
        let mut state = State::new(
            Parameters {
                coverage: 0.,
                kind: 1.,
                wind: [0.3, 0.1],
                time_scale: 1.,
                tower: None,
            },
            5.,
            0,
        )?;
        state.set_ground(GroundState::new(vec![amount], 1., 244_000.)?);

        let mut controls = Controls::new();
        let station = controls
            .slider("ridge.station", "Station", 0.0..=85.)
            .step(0.01)
            .default(0.)
            .add()?;
        let depth = controls
            .slider("ridge.depth", "Depth", -4.0..=4.0)
            .step(0.01)
            .default(0.)
            .add()?;
        // Keep the low Sun inside the forest framing throughout the crossing.
        let camera = move |x, z| {
            if crossing {
                Camera::look_at([x, 4.5, z], [x, 12.5, z - 100.], 36.)
            } else if forest {
                Camera::look_at([x, 4.5, z], [x, 12.5, z - 100.], 24.)
            } else {
                Camera::look_at([x, 2., z], [x, 9.34, z - 100.], 34.)
            }
        };
        let path = water
            .sun_path_provider()
            .ok_or("missing caustic provider")?;
        let game = SkyGame::new(controls, camera(0., 0.), move |controls, sky| {
            sky.camera = camera(controls.get(station), controls.get(depth));
            sky.sun_elevation_degrees = 4.2;
            sky.sun_azimuth_degrees = 0.;
        })
        .with_look(Look::reference())
        .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?
        .with_meshes(meshes)?
        .with_recipe_temporal_sampling()
        .with_sun_path(Some(path))
        .with_contribution(Box::new(water), || ContentStatus::Drawn(1))
        .with_sky_overlay(Some(Aerosol::default()))
        .with_sun_optical_depth(shade.provider()?)
        .and_fixed_update(move |tick, step| {
            if tick > 0 {
                state.step(tick, step.as_secs_f64()).expect("weather tick");
            }
            publication
                .publish(Arc::new(state.clone()))
                .expect("fixed weather");
        })
        .with_contribution(Box::new(shade), || ContentStatus::Drawn(1));
        Ok((game, tap))
    }

    fn profile() -> ShadeConfig {
        ShadeConfig {
            seed: 39,
            model: Profile {
                pitch: 4600.0,
                puff_fade: 300.0,
                puff_erosion: 0.85,
                period: 1800.0,
                detail_mean: 0.5,
                erosion: 0.61,
            },
            types: vec![
                Type {
                    base: 1600.0,
                    depth: [465.0, 680.0],
                    liquid_water: 0.000_350,
                    droplet_radius: 10e-6,
                    deck: 1.0,
                    profile: [0.65, 0.19],
                },
                Type {
                    base: 1600.0,
                    depth: [1550.0, 2900.0],
                    liquid_water: 0.000_335,
                    droplet_radius: 11e-6,
                    deck: 0.5,
                    profile: [0.45, 0.33],
                },
                Type {
                    base: 1600.0,
                    depth: [1450.0, 3800.0],
                    liquid_water: 0.000_320,
                    droplet_radius: 12e-6,
                    deck: 0.0,
                    profile: [0.25, 0.47],
                },
            ],
            volume: thrum_clouds::WeatherVolumeProfile::default(),
            weather: WeatherProfile {
                size: 256,
                texels: vec![20.0, 80.0, 320.0, 1600.0],
                maximum_age: 0.5,
            },
            sun: SunProfile {
                size: 256,
                levels: [
                    SunLevel {
                        texel: 80.0,
                        slices: 96,
                        maximum_age: 8.0 / 120.0,
                    },
                    SunLevel {
                        texel: 320.0,
                        slices: 128,
                        maximum_age: 32.0 / 120.0,
                    },
                    SunLevel {
                        texel: 1600.0,
                        slices: 128,
                        maximum_age: 128.0 / 120.0,
                    },
                ],
                ground_size: 1024,
                lowest_elevation: 2.0_f64.to_radians(),
                border_fraction: 0.1,
            },
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::shared::{self, Failure};
    use std::{path::PathBuf, time::Duration};
    use thrum_app::{
        offscreen::Offscreen,
        sky::{ContentStatus, SkyGame},
    };
    use thrum_render::{
        capabilities::{DeviceProfile, DeviceRecipe},
        synthetic::CaptureSource,
    };
    #[expect(
        clippy::print_stderr,
        clippy::print_stdout,
        reason = "record submissions and pass times for inspection"
    )]
    pub(super) fn run() -> Result<(), Failure> {
        let mut args = std::env::args().skip(1);
        let dir = PathBuf::from(args.next().ok_or("output folder")?);
        std::fs::create_dir_all(&dir)?;
        let profile = match args.next().as_deref() {
            Some("portable") => DeviceProfile::Portable,
            Some("native") => DeviceProfile::Native,
            _ => return Err("select portable or native".into()),
        };
        let amount = args.next().ok_or("fog amount")?.parse()?;
        let mode = args.next().ok_or(
            "linear, still, forest, motion, cost, or crossing-{linear,still,motion,motion-linear,cost}",
        )?;
        let is_crossing = mode.starts_with("crossing-");
        let base_mode = mode.strip_prefix("crossing-").unwrap_or(&mode);
        let (game, tap) = shared::scene(
            amount,
            matches!(base_mode, "forest" | "motion" | "motion-linear") || is_crossing,
            is_crossing,
        )?;
        let station = args
            .next()
            .map(|arg| arg.parse::<f32>())
            .transpose()?
            .unwrap_or(if is_crossing { 73.6 } else { 0. });
        let depth_z = args
            .next()
            .map(|arg| arg.parse::<f32>())
            .transpose()?
            .unwrap_or(0.);
        let recipe = match profile {
            DeviceProfile::Native => "apple-tile",
            DeviceProfile::Portable => "portable",
        };
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::METAL;
        let instance = wgpu::Instance::new(desc);
        let gpu = pollster::block_on(
            DeviceRecipe {
                profile,
                ..Default::default()
            }
            .open(&instance, None),
        )
        .map_err(|e| format!("{e:?}"))?;
        let caps = gpu
            .capabilities
            .with_recipe_override(recipe)
            .map_err(|e| format!("{e:?}"))?;
        eprintln!("{:?} {:?}", gpu.adapter.get_info(), caps.recipe());
        let mut run = Offscreen::new(game, &gpu.device, &caps, &gpu.queue, [1280, 720])?;
        run.parameters(&format!(
            r#"{{"ridge.station":{station},"ridge.depth":{depth_z}}}"#
        ))?;
        run.parameters(r#"{"profiler.enabled":true}"#)?;
        run.set_timing_requested(true);
        let cost = base_mode == "cost";
        let linear = matches!(base_mode, "linear" | "motion-linear");
        if !cost {
            run.enable_capture_from(
                1,
                thrum_render::runtime::CaptureLimits::default(),
                if linear {
                    CaptureSource::SceneLinear
                } else {
                    CaptureSource::Sdr
                },
            )?;
        }
        let mut tick = 0;
        loop {
            tick += 1;
            let warm = run.step_at(Duration::ZERO)?;
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            if warm.submitted {
                drop(completed(&mut run));
            }
            if let Some(error) = run.host().contribution_error() {
                return Err(error.to_owned().into());
            }
            if !cost && warm.submitted {
                let image = submitted(&mut run, &gpu.device);
                run.recycle(image);
            }
            match run.game().content_status() {
                Some(ContentStatus::Drawn(_)) => break,
                Some(ContentStatus::Failed(e)) => return Err(format!("{e:?}").into()),
                _ if tick == 599 => return Err("content timeout".into()),
                _ => {}
            }
        }
        tick = 0;
        run.invalidate_history();
        eprintln!("reconstruction {:?}", run.host().resolved_reconstructor());
        if base_mode == "motion" {
            return crossing(&mut run, &dir, is_crossing);
        }
        if base_mode == "motion-linear" {
            return crossing_motion_linear(&mut run, &gpu.device, &dir, depth_z);
        }
        let mut timed = 0;
        for i in 0..if cost { 36 } else { 12 } {
            loop {
                tick += 1;
                if run
                    .step_at(Duration::from_secs_f64(f64::from(tick) / 60.))?
                    .submitted
                {
                    break;
                }
            }
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            if let Some(error) = run.host().contribution_error() {
                return Err(error.to_owned().into());
            }
            let sample = completed(&mut run);
            if let Some(times) = sample.gpu_pass_ns {
                timed += 1;
                for pass in times.passes() {
                    println!("{i} {} {}", pass.name, pass.nanoseconds);
                }
            } else if cost {
                eprintln!("timing fault {:?}", sample.timing_fault);
            }
            if !cost {
                let image = submitted(&mut run, &gpu.device);
                if i == 0 || i == 11 {
                    eprintln!("{i} {:?} {:?}", image.extent, image.exposure_gpu_words);
                    if linear {
                        std::fs::write(dir.join(format!("{i}.rgba16f")), &image.rgba)?;
                    } else {
                        image::save_buffer(
                            dir.join(format!("{i}.png")),
                            &image.rgba,
                            image.extent[0],
                            image.extent[1],
                            image::ColorType::Rgba8,
                        )?;
                    }
                }
                run.recycle(image);
            }
        }
        if cost && timed < 24 {
            return Err("missing pass timings".into());
        }
        if linear {
            use thrum_test_support::readback::{self, Mip};
            let ground = tap
                .ground_condensate_products()
                .ok_or("missing ground products")?;
            for (name, texture) in [
                ("band", ground.band),
                ("medium", ground.medium.coefficients),
            ] {
                eprintln!("{name} {:?} {:?}", texture.size(), texture.format());
                let bytes = readback::texture(&gpu.device, &gpu.queue, &texture, Mip::level(0), ..);
                std::fs::write(dir.join(name), &bytes)?;
                if (name == "band" || amount > 0.) && bytes.iter().all(|&b| b == 0) {
                    return Err(format!("empty {name}").into());
                }
            }
        }
        Ok(())
    }
    fn crossing(
        run: &mut Offscreen<SkyGame>,
        dir: &std::path::Path,
        near_trunk: bool,
    ) -> Result<(), Failure> {
        use std::{collections::BTreeMap, io::Write};
        use thrum_app::offscreen::clock::{OpportunityClock, Timebase};
        let mut clock = OpportunityClock::new(std::time::Instant::now(), 30, Timebase::Elapsed)?;
        let mut ledger = std::fs::File::create(dir.join("motion.tsv"))?;
        let mut pending = BTreeMap::new();
        let mut count = 0;
        let mut finished = false;
        loop {
            while let Some(sample) = run.completed()? {
                if let Some(times) = sample.gpu_pass_ns {
                    for pass in times.passes() {
                        writeln!(
                            ledger,
                            "pass\t{}\t{}\t{}",
                            sample.submission_order, pass.name, pass.nanoseconds
                        )?;
                    }
                }
            }
            while let Some(image) = run.image()? {
                let order = image.sample.submission_order;
                let (elapsed, station) = pending.remove(&order).ok_or("unknown motion frame")?;
                writeln!(ledger, "frame\t{count}\t{order}\t{elapsed}\t{station}")?;
                std::fs::write(dir.join(format!("{count:04}.rgba")), &image.rgba)?;
                count += 1;
                run.recycle(image);
            }
            if finished && pending.is_empty() {
                break;
            }
            let next = clock.next_opportunity();
            let elapsed = next.scenario_time.as_secs_f32();
            if elapsed > 45. {
                return Err("unretired motion frames".into());
            }
            if !finished && pending.len() < 3 {
                let t = ((elapsed - 1.) / 12.).clamp(0., 1.);
                let station = if near_trunk {
                    72.2 + 2.5 * (1. - (t * std::f32::consts::TAU).cos())
                } else {
                    38. * (1. - (t * std::f32::consts::TAU).cos())
                };
                run.parameters(&format!(r#"{{"ridge.station":{station}}}"#))?;
                if run.step_for(&next)?.submitted {
                    pending.insert(
                        run.last_submission().ok_or("missing frame number")?,
                        (elapsed, station),
                    );
                    finished = elapsed >= 14.;
                }
                if let Some(error) = run.host().contribution_error() {
                    return Err(error.to_owned().into());
                }
            }
        }
        if run.omissions() != 0 || count < 24 {
            return Err(format!("{count} frames, {} omissions", run.omissions()).into());
        }
        Ok(())
    }

    fn crossing_motion_linear(
        run: &mut Offscreen<SkyGame>,
        device: &wgpu::Device,
        dir: &std::path::Path,
        depth_z: f32,
    ) -> Result<(), Failure> {
        use std::io::Write;
        let mut ledger = std::fs::File::create(dir.join("motion-linear.tsv"))?;
        let mut tick = 0_u32;
        // Traverse steadily at 60 Hz across the near trunk (x = 73.6) into the open gap (x = 76.2),
        // saving scene-linear frames while the camera is actively moving.
        for frame in 0..=48_u32 {
            let t = f32::from(u16::try_from(frame).expect("frame fits in u16")) / 48.0;
            let station = 72.4 + 4.0 * t;
            run.parameters(&format!(
                r#"{{"ridge.station":{station},"ridge.depth":{depth_z}}}"#
            ))?;
            loop {
                tick += 1;
                if run
                    .step_at(Duration::from_secs_f64(f64::from(tick) / 60.))?
                    .submitted
                {
                    break;
                }
            }
            device.poll(wgpu::PollType::wait_indefinitely())?;
            if let Some(error) = run.host().contribution_error() {
                return Err(error.to_owned().into());
            }
            drop(completed(run));
            let image = submitted(run, device);
            writeln!(ledger, "{frame}\t{station:.4}")?;
            if matches!(frame, 10 | 14 | 15 | 18 | 22 | 36 | 46) {
                std::fs::write(dir.join(format!("m{frame:02}.rgba16f")), &image.rgba)?;
            }
            run.recycle(image);
        }
        Ok(())
    }

    fn completed(run: &mut Offscreen<SkyGame>) -> thrum_render::runtime::FrameSample {
        thrum_test_support::wait::until("ridge frame", Duration::from_secs(30), || {
            run.completed().expect("frame timing")
        })
    }

    fn submitted(
        run: &mut Offscreen<SkyGame>,
        device: &wgpu::Device,
    ) -> thrum_render::runtime::SubmittedImage {
        thrum_test_support::wait::until("ridge readback", Duration::from_secs(30), || {
            device.poll(wgpu::PollType::Poll).expect("poll readback");
            run.image().expect("submitted image")
        })
    }
}
