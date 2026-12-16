//! WP9.1 Metal guard: water scenes with a mirror view and craft-and-floats admit
//! ray demand, preserve ordinary rebuilds when unrequested, fall back cleanly on
//! preparation failure, and keep the mirror view and structure across extent
//! changes and device replacement.

thrum_test_support::macos_gpu_test! {
fn water_scene_admits_ray_structure_fallback_resize_and_device_replacement() {
    use crate::support::optics::{Fixed, camera, sun};
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };
    use thrum_app::sky::StillWorld;
    use thrum_render::{
        capabilities::{DeviceCapabilities, HardwareRequest, RayStructureSelection},
        contribution::{
            ContributionCandidate, ContributionFrame, ContributionPasses, SceneContribution,
            SceneContributions, SceneSurface,
        },
        extract::SourceTick,
        present::SurfaceProfile,
        runtime::{FrameConfig, FrameError, FrameHost, FrameWorld, SurfaceOutput},
        synthetic::{OUTPUT_FORMAT, SyntheticScene},
    };
    use thrum_test_support::{Profile, Restriction, wait};
    use thrum_water::{
        Optics, Profile as WaterProfile, Water,
        query::{BodyQuery, QueryLimits, QueryPoint},
    };
    use thrum_water_model::{Bed, Body as WaterBody, BodyKind, Map, Stage};
    use water_scene::floating::{Body, CraftAndFloats, Hull};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Hook {
        Candidate(bool),
        Rebuild(bool),
    }

    struct Probe {
        hooks: Arc<Mutex<Vec<Hook>>>,
        fail_on_ray_demand: bool,
    }

    impl SceneContribution for Probe {
        fn supports_candidate_preparation(&self) -> bool {
            true
        }

        fn prepare_candidate(
            &self,
            surface: &SceneSurface<'_>,
        ) -> Result<ContributionCandidate, FrameError> {
            self.hooks
                .lock()
                .expect("hook log")
                .push(Hook::Candidate(surface.ray_demand));
            if self.fail_on_ray_demand && surface.ray_demand {
                // Trigger a real Metal GPU validation error inside the host's error scopes
                // after Water and Draw have already staged their traced candidates.
                let module = surface.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("water ray fault fixture shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        "@compute @workgroup_size(1) fn valid_entry() {}".into(),
                    ),
                });
                let _pipeline = surface.device.compute(&wgpu::ComputePipelineDescriptor {
                    label: Some("water traced-only pipeline fault"),
                    layout: None,
                    module: &module,
                    entry_point: Some("missing_entry"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                });
            }
            Ok(ContributionCandidate::new(
                self.passes(),
                self.effect_graph(),
                |_: &mut Self| {},
            ))
        }

        fn rebuild(&mut self, surface: &SceneSurface<'_>) -> Result<(), FrameError> {
            self.hooks
                .lock()
                .expect("hook log")
                .push(Hook::Rebuild(surface.ray_demand));
            Ok(())
        }

        fn passes(&self) -> ContributionPasses {
            ContributionPasses::default()
        }

        fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}
    }

    let Some(gpu) = thrum_test_support::gpu("water ray admission", Some(wgpu::Backend::Metal))
    else {
        return;
    };
    if !gpu
        .adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
    {
        thrum_test_support::skip("water ray admission", "Metal adapter has no ray queries");
        return;
    }

    let make_device = |generation: u64| -> (wgpu::Device, wgpu::Queue, DeviceCapabilities) {
        let request = HardwareRequest::parse("ray-query").expect("ray-query request");
        let fresh = gpu.fresh_adapter();
        let (device, queue, caps) = fresh
            .device_with_hardware(Profile::Native, &Restriction::default(), generation, &request)
            .expect("Metal ray queries");
        let caps = caps
            .with_recipe_override("apple-tile")
            .expect("Apple tile recipe");
        (device, queue, caps)
    };

    let make_water_and_fleet = || {
        let heights = vec![-4.0_f64; 11 * 7];
        let map = Map::prepare(
            Bed::new([-20.0, -12.0], 4.0, [11, 7], heights).expect("bed"),
            vec![WaterBody {
                kind: BodyKind::Sea,
                name: "sea".into(),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.0,
                    value: 0.0,
                },
                fetch: 100.0,
                gains: [0.0; 4],
            }],
            thrum_water_model::Profile {
                margin_height: 0.5,
                swash_ratio: 0.7,
            },
        )
        .expect("sea map");
        let water_profile = WaterProfile {
            omit_waves: true,
            scene_mirror: true,
            optics: Some(Optics::default()),
            query: Some(QueryLimits {
                points: 64,
                max_age: 3,
            }),
            ..WaterProfile::default()
        };
        let water = Water::mapped(
            Arc::new(Mutex::new(map)),
            thrum_sea_model::Spectrum::still(),
            water_profile,
        )
        .expect("water");
        let report = water.report();
        let mailbox = water.query_mailbox().expect("water query mailbox");
        let bodies = vec![
            Body::new(0, Hull::Craft, [0.0, 0.0], 0.0, 0.0),
            Body::new(1, Hull::Float, [-4.0, 2.0], 0.0, 0.0),
            Body::new(2, Hull::Float, [4.0, -2.0], 0.0, 0.0),
        ];
        let (_fleet, draw) = CraftAndFloats::new(bodies, water.optics_bodies());
        (water, draw, report, mailbox)
    };

    let make_output = |device: &wgpu::Device, extent: [u32; 2]| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water ray admission output"),
            size: wgpu::Extent3d {
                width: extent[0],
                height: extent[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OUTPUT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    };

    let make_host = |caps: &DeviceCapabilities,
                     queue: &wgpu::Queue,
                     extent: [u32; 2],
                     ray_structure: bool| {
        let eye = camera([0.0, 7.0, 12.0], [0.0, 0.0, 0.0], 0.85, 1.0 / 2048.0);
        let light = sun(35.0, 0.3);
        let mut scene = SyntheticScene::grid(1).expect("empty slot");
        scene.instances[0].deactivate();
        scene.view = eye;
        scene.ray_structure = ray_structure;
        let profile = SurfaceProfile {
            extent,
            format: OUTPUT_FORMAT,
        };
        pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: extent,
                surface: Some(profile),
            },
            StillWorld::default(),
            Fixed::new(&eye, light),
            scene,
            1.0,
        ))
        .expect("water ray host")
    };

    let drive_frame = |host: &mut FrameHost<StillWorld, Fixed>,
                       device: &wgpu::Device,
                       extent: [u32; 2]| {
        let (_tex, view) = make_output(device, extent);
        let output = SurfaceOutput {
            view: &view,
            extent,
        };
        assert!(
            host.drive(Duration::from_millis(17), Some(&output))
                .expect("drive frame")
                .submitted
        );
        wait::until("water frame completion", Duration::from_secs(5), || {
            device.poll(wgpu::PollType::Poll).expect("Metal progress");
            host.poll_completed().expect("completion")
        })
    };

    let submit_capture = |host: &mut FrameHost<StillWorld, Fixed>,
                          device: &wgpu::Device,
                          extent: [u32; 2]| {
        let (_tex, view) = make_output(device, extent);
        let output = SurfaceOutput {
            view: &view,
            extent,
        };
        host.enable_submitted_capture(1).expect("submitted capture");
        assert!(
            host.drive(Duration::from_millis(17), Some(&output))
                .expect("drive frame")
                .submitted
        );
        let image = wait::until("submitted water frame", Duration::from_secs(5), || {
            device.poll(wgpu::PollType::Poll).expect("Metal progress");
            host.try_submitted_image().expect("submitted readback")
        });
        wait::until("water frame completion", Duration::from_secs(5), || {
            device.poll(wgpu::PollType::Poll).expect("Metal progress");
            drop(host.poll_completed().expect("completion"));
            (host.pending_frames() == 0).then_some(())
        });
        image
    };

    let initial_extent = [96, 54];
    let resized_extent = [128, 72];
    let (device, queue, caps) = make_device(1);

    // 1. Admitted scene structure alone with mirror view, body queries, dropped candidate,
    // extent resize, and device replacement.
    {
        let mut host = make_host(&caps, &queue, initial_extent, true);
        let (water, draw, report, mailbox) = make_water_and_fleet();
        host.attach_scene_contribution(Box::new(SceneContributions::new(vec![
            draw,
            Box::new(water),
        ])))
        .expect("attach water and fleet with ray structure");

        assert_eq!(host.ray_structure_selection(), RayStructureSelection::Enabled);
        let graph = host.scene_graph().expect("scene graph");
        assert!(
            graph
                .pass_names()
                .any(|name| name == "ray structure build"),
            "expected ray structure pass in graph"
        );
        assert!(
            graph.pass_names().any(|name| name.contains("water surface")),
            "expected water surface pass in graph"
        );

        let frame1 = drive_frame(&mut host, &device, initial_extent);
        assert_eq!(frame1.shadow_selection.fallback, None);
        assert!(
            report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .is_some(),
            "mirror view must be active with ray demand"
        );
        let endpoint = host.world().source();
        let use_endpoint = SourceTick {
            tick: endpoint.tick + 1,
            ..endpoint
        };
        mailbox.post(
            endpoint,
            vec![BodyQuery {
                id: 1,
                generation: 1,
                points: vec![QueryPoint {
                    position: [0.0, 0.0],
                    radius: 0.25,
                    use_tick: use_endpoint.tick,
                }],
            }],
        );
        host.ask_tick_stage().expect("water query tick stage");
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("query readback");

        // Prepare and drop a traced candidate on the already-accepted Water (stale epoch):
        // accepted QueryMailbox answers, mirror views, and WaterReport must survive untouched.
        assert!(
            !host
                .resize_scene_surface_if(resized_extent, || false)
                .expect("aborted resize must not fail"),
            "stale epoch must drop the candidate without publishing"
        );
        let answers = mailbox.drain(use_endpoint, Duration::from_millis(17));
        assert_eq!(
            answers.len(),
            1,
            "dropped candidate must preserve accepted GPU query answers in QueryMailbox"
        );
        assert_eq!(answers[0].id, 1);
        assert!(
            answers[0].points.len() == 1 && answers[0].points[0].surface.sample.height.is_finite(),
            "accepted GPU query height must survive a dropped candidate"
        );
        assert!(
            report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .is_some(),
            "accepted mirror view report must survive a dropped candidate"
        );

        // Change extent with ray demand: keeps mirror view and ray structure.
        assert!(
            host.resize_scene_surface(resized_extent)
                .expect("resize with ray demand")
        );
        assert_eq!(host.ray_structure_selection(), RayStructureSelection::Enabled);
        let resized_graph = host.scene_graph().expect("resized graph");
        assert!(
            resized_graph
                .pass_names()
                .any(|name| name == "ray structure build"),
            "ray structure pass must survive extent resize"
        );
        let _frame2 = drive_frame(&mut host, &device, resized_extent);
        assert!(
            report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .is_some(),
            "mirror view must survive extent resize"
        );

        // Device replacement: has both mirror view and ray structure before its first ready frame.
        let (device2, queue2, caps2) = make_device(2);
        let profile2 = SurfaceProfile {
            extent: resized_extent,
            format: OUTPUT_FORMAT,
        };
        let mut candidate = pollster::block_on(
            host.device_prepare_inputs()
                .expect("device prepare inputs")
                .prepare(&caps2, &queue2, Some(profile2)),
        )
        .expect("prepare replacement device");
        host.publish_device(&mut candidate)
            .expect("publish replacement device");

        // Verified BEFORE the first frame on generation 2 is submitted.
        assert_eq!(host.ray_structure_selection(), RayStructureSelection::Enabled);
        let replaced_graph = host.scene_graph().expect("replaced graph");
        assert!(
            replaced_graph
                .pass_names()
                .any(|name| name == "ray structure build"),
            "ray structure pass must be prepared before first ready frame on replacement device"
        );
        assert!(
            replaced_graph
                .pass_names()
                .any(|name| name.contains("water surface")),
            "water surface pass must be prepared on replacement device"
        );
        let _frame3 = drive_frame(&mut host, &device2, resized_extent);
        assert!(
            report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .is_some(),
            "mirror view must draw on replacement device"
        );
    }

    // 2. Ordinary rebuild path with no ray request vs. failed traced attempt (`PreparationFailed`).
    let control_rgba = {
        let mut host = make_host(&caps, &queue, initial_extent, false);
        let (water, draw, report, _mailbox) = make_water_and_fleet();
        let hooks = Arc::new(Mutex::new(Vec::new()));
        let probe = Probe {
            hooks: Arc::clone(&hooks),
            fail_on_ray_demand: false,
        };
        host.attach_scene_contribution(Box::new(SceneContributions::new(vec![
            draw,
            Box::new(water),
            Box::new(probe),
        ])))
        .expect("attach without ray request");
        assert_eq!(
            host.ray_structure_selection(),
            RayStructureSelection::NotRequested
        );
        assert_eq!(
            *hooks.lock().expect("hook log"),
            [Hook::Rebuild(false)],
            "no ray request must use the ordinary rebuild hooks"
        );
        let first = submit_capture(&mut host, &device, initial_extent);
        assert!(
            report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .is_some(),
            "mirror view draws in ordinary path"
        );
        first.rgba
    };

    // 3. Failed traced attempt: reports `PreparationFailed`, water still draws, bytes equal control.
    {
        let mut host = make_host(&caps, &queue, initial_extent, true);
        let (water, draw, report, _mailbox) = make_water_and_fleet();
        let hooks = Arc::new(Mutex::new(Vec::new()));
        let fault = Probe {
            hooks: Arc::clone(&hooks),
            fail_on_ray_demand: true,
        };
        host.attach_scene_contribution(Box::new(SceneContributions::new(vec![
            draw,
            Box::new(water),
            Box::new(fault),
        ])))
        .expect("attach with traced fault falls back to Maps");
        assert_eq!(
            host.ray_structure_selection(),
            RayStructureSelection::PreparationFailed
        );
        assert_eq!(
            *hooks.lock().expect("hook log"),
            [Hook::Candidate(true), Hook::Candidate(false)],
            "traced candidate attempt must fail and retry cleanly via Maps candidate"
        );
        let first = submit_capture(&mut host, &device, initial_extent);
        assert!(
            report
                .lock()
                .expect("water report")
                .submitted_mirrors
                .is_some(),
            "water and mirror view still draw after fallback"
        );
        assert_eq!(
            first.rgba, control_rgba,
            "first submission after PreparationFailed must equal the no-request control byte for byte"
        );
    }
}
}
